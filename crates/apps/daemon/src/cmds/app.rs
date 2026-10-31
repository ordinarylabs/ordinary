// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

use crate::{ProvisionMode, traverse};
use anyhow::bail;
use getrandom::SysRng;
use getrandom::rand_core::Rng;
use hashbrown::HashMap;
use ordinary_app::server::OrdinaryAppServer;
use ordinary_app::server::start::ProxyListeners;
use ordinary_auth::OrdinaryAuth;
use ordinary_config::{
    APP_CONFIG_FILENAME, FfiVersion, OrdinaryAppConfig, OrdinaryHostConfig, STANDARD_HTTP_PORT,
    STANDARD_HTTPS_PORT,
};
use ordinary_server_utils::{NODE_ID, ORDINARYD_SEMVER, SecurityMode, shutdown_signal};
use ordinary_storage::bytes::Bytes;
use ordinary_storage::saferlmdb::EnvBuilder;
use ordinary_storage::{OrdinaryStorage, saferlmdb};
use ordinary_types::json_to_flexbuffer_vec;
use parking_lot::Mutex;
use rand_chacha::rand_core::SeedableRng;
use rustc_hash::FxHashMap;
use std::fs::File;
use std::io::Write;
use std::net::Ipv6Addr;
use std::path::Path;
use std::str::FromStr;
use std::sync::Arc;
use tokio::net::TcpListener;
use uuid::Uuid;

#[expect(
    clippy::fn_params_excessive_bools,
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::missing_panics_doc,
    clippy::similar_names
)]
pub async fn run(
    project_dir: impl AsRef<Path>,
    host: Option<&str>,
    data_dir: impl AsRef<Path>,
    log_sizes: bool,
    insecure: bool,
    insecure_cookies: bool,
    log_headers: bool,
    log_ips: bool,
    https_port: Option<u16>,
    http_port: Option<u16>,
    provision: &ProvisionMode,
    danger_dns_no_verify: bool,
) -> anyhow::Result<()> {
    tracing::debug!("starting app...");

    tracing::debug!("reading config...");
    let mut config = OrdinaryAppConfig::get(&project_dir, host, true)?;
    let host = config.host(host);

    if let Some(host) = host.as_deref() {
        tracing::debug!("running with host {host}...");
    } else {
        tracing::debug!("running without host...");
    }

    tracing::debug!("validating config...");
    config.validate(host.as_deref())?;

    let project_dir = project_dir.as_ref();

    if !danger_dns_no_verify {
        OrdinaryAppServer::verify_custom_domains(&config, host.as_deref()).await?;
    }

    let domain = config.domain(host.as_deref())?;

    let app_dir = data_dir.as_ref().join("apps").join(&domain);

    tracing::debug!("setting up DB environment...");
    let store_path = app_dir.join("data");
    std::fs::create_dir_all(&store_path)?;

    let ps = page_size::get() as u64;

    let storage_size = match &config.storage_size {
        Some(s) => *s,
        None => OrdinaryAppConfig::default_storage_size().unwrap_or_default(),
    };

    // round up to full OS page
    let remainder = storage_size % ps;
    let mapsize = (storage_size - remainder) + ps;

    tracing::info!(mapsize = %bytesize::ByteSize(mapsize).display().si_short());

    let env = Arc::new(unsafe {
        let mut env_builder = EnvBuilder::new()?;
        env_builder.set_maxreaders(126)?;
        env_builder.set_mapsize(usize::try_from(mapsize)?)?;
        env_builder.set_maxdbs(14)?;
        env_builder.open(
            store_path.to_str().expect("store_path not a str"),
            // todo: flags should be configurable
            // &(saferlmdb::open::Flags::NORDAHEAD
            //                | saferlmdb::open::Flags::WRITEMAP
            //                | saferlmdb::open::Flags::MAPASYNC),
            &saferlmdb::open::Flags::NORDAHEAD,
            0o600,
        )?
    });

    tracing::debug!("setting up auth...");
    let keys_dir = app_dir.join("keys");
    std::fs::create_dir_all(&keys_dir)?;

    let auth_key_path = keys_dir.join("auth");

    let auth_key: [u8; 32] = if auth_key_path.exists() && auth_key_path.is_file() {
        let auth_key = std::fs::read(&auth_key_path)?;
        let auth_key: [u8; 32] = auth_key[..].try_into()?;
        auth_key
    } else {
        let mut auth_key = [0u8; 32];
        let mut rng = rand_chacha::ChaCha20Rng::try_from_rng(&mut SysRng)?;

        rng.fill_bytes(&mut auth_key[..]);

        let mut auth_key_file = File::create(auth_key_path)?;
        auth_key_file.write_all(&auth_key)?;
        auth_key_file.flush()?;

        auth_key
    };

    tracing::debug!("initializing auth...");
    let auth = Arc::new(OrdinaryAuth::new(
        domain.clone(),
        config.auth.clone(),
        auth_key,
        env.clone(),
    )?);

    tracing::debug!("initializing storage...");
    let storage_key_path = keys_dir.join("storage");

    let storage_key: [u8; 32] = if storage_key_path.exists() && storage_key_path.is_file() {
        let storage_key = std::fs::read(&storage_key_path).expect("failed to read storage key");
        let storage_key: [u8; 32] = storage_key[..]
            .try_into()
            .expect("failed to get fixed storage key");
        storage_key
    } else {
        let mut storage_key = [0u8; 32];
        let mut rng = rand_chacha::ChaCha20Rng::try_from_rng(&mut SysRng)?;

        rng.fill_bytes(&mut storage_key[..]);

        let mut storage_key_file =
            File::create(storage_key_path).expect("failed to create storage key file");
        storage_key_file
            .write_all(&storage_key)
            .expect("failed to write storage key");
        storage_key_file
            .flush()
            .expect("failed to flush storage key");

        storage_key
    };

    let host_config = Arc::new(
        host.as_deref()
            .and_then(|host| {
                OrdinaryHostConfig::get(data_dir.as_ref().join("hosts").join(host), false).ok()
            })
            .unwrap_or_default(),
    );

    let storage = Arc::new(
        OrdinaryStorage::new(
            host_config.limits.storage.clone(),
            if let Some(database_config) = &config.database {
                database_config.models.clone()
            } else {
                vec![]
            },
            storage_key,
            &env,
            log_sizes,
            Some(app_dir.join("functions")),
            host.as_deref().map(|host| {
                data_dir
                    .as_ref()
                    .join("hosts")
                    .join(host)
                    .join("extensions")
            }),
        )
        .await?,
    );

    tracing::debug!("getting config for send...");
    let config_for_send = config.for_send()?;

    let config_json = serde_json::to_string_pretty(&config_for_send)?;
    std::fs::write(app_dir.join(APP_CONFIG_FILENAME), config_json)?;

    tracing::debug!("instantiating app...");

    let server_span = tracing::info_span!("ordinaryd", version = %*ORDINARYD_SEMVER, node = %*NODE_ID, pid = std::process::id());

    let app = Arc::new(
        OrdinaryAppServer::new(
            config_for_send,
            &host_config,
            &app_dir,
            auth,
            storage,
            !insecure,
            !insecure_cookies,
            log_headers,
            log_ips,
            Some(server_span),
            None,
            None,
        )
        .await?,
    );

    let app_clone = app.clone();

    if let Some(database_config) = &config.database
        && let Some(seeds_path) = &database_config.seeds_path
    {
        tracing::debug!("seeding database...");
        let seeds_path = project_dir.join(seeds_path);
        let items_json = std::fs::read(&seeds_path)?;

        let read_items: Vec<ordinary_types::JsonDatabaseItem> =
            serde_json::from_slice(&items_json)?;
        let model_map = config.database_model_map();

        let mut write_items = Vec::with_capacity(read_items.len());

        for item in read_items {
            if let Some(model_config) = model_map.get(&item.instance_of) {
                let mut item_builder =
                    flexbuffers::Builder::new(&flexbuffers::BuilderOptions::SHARE_NONE);
                let mut item_vector = item_builder.start_vector();

                for field in &model_config.fields {
                    if let Some(value) = item.fields.get(&field.name) {
                        json_to_flexbuffer_vec(&field.kind, value, &mut item_vector)?;
                    }
                }

                item_vector.end_vector();

                let uuid = app.put_item(
                    model_config.idx,
                    &Bytes::copy_from_slice(item_builder.view()),
                    item.uuid
                        .as_ref()
                        .and_then(|uuid| Uuid::from_str(uuid).ok()),
                )?;

                let mut write_item = item.clone();
                let uuid_string = Uuid::from_slice(uuid.as_ref())?.to_string();

                write_item.uuid = Some(uuid_string);
                write_items.push(write_item);
            }
        }

        let stringified_write_items = serde_json::to_string_pretty(&write_items)?;
        std::fs::write(seeds_path, stringified_write_items.as_bytes())?;
    }

    if let Some(assets) = &config.assets {
        tracing::debug!("copying assets...");

        let Some(assets_dir_path) = &assets.dir_path else {
            bail!("assets.dir_path cannot be unset");
        };

        let parent_path = &project_dir.join(assets_dir_path);

        let assets_path_content = Arc::new(Mutex::new(Vec::new()));

        traverse(parent_path, &|entry| {
            let path = entry.path();

            if path.ends_with(".DS_Store") {
                tracing::warn!("ignoring .DS_Store");
            } else if let Ok(content) = std::fs::read(&path)
                && let Ok(path) = path.strip_prefix(parent_path)
                && let Some(path) = path.to_str()
            {
                let mut lock = assets_path_content.lock();
                lock.push((path.to_string(), content));
            }
        })?;

        let mut assets = vec![];

        for (path, content) in assets_path_content.lock().iter() {
            assets.push((path.clone(), content.clone()));
        }

        for (path, content) in &assets {
            app_clone.put_asset(path, content).await?;
        }
    }

    if let Some(function_configs) = config.functions.as_mut() {
        if !function_configs.is_empty() {
            tracing::debug!("uploading functions...");
        }

        for function_config in function_configs {
            function_config.load_bindgen();

            let function_bytes = match function_config.ffi_validated().version {
                FfiVersion::V1 => {
                    if let Some(bin) = &function_config.bin {
                        if let Some(reference) = &function_config.r#ref
                            && let Some(ref_dir) = project_dir.join(reference).parent()
                        {
                            std::fs::read(ref_dir.join(bin))?
                        } else {
                            std::fs::read(bin)?
                        }
                    } else {
                        continue;
                    }
                }
            };

            app.set_function(function_config.name_validated(), function_bytes.as_slice())
                .await?;
        }
    }

    let mut proxy_listeners: ProxyListeners = FxHashMap::default();

    tracing::debug!("initializing listeners...");

    for (port, routers) in &app.servers.0 {
        for (domain, _) in routers {
            let listener = TcpListener::bind((Ipv6Addr::UNSPECIFIED, *port)).await?;

            if let Some(map) = proxy_listeners.get_mut(port) {
                map.insert(domain.clone(), listener);
            } else {
                let mut map = HashMap::new();
                map.insert(domain.clone(), listener);

                proxy_listeners.insert(*port, map);
            }
        }
    }

    let insecure_redirect_listener = if insecure {
        None
    } else {
        let insecure_redirect_port = http_port.unwrap_or(
            config
                .http_port(host.as_deref())
                .unwrap_or(STANDARD_HTTP_PORT),
        );

        Some(TcpListener::bind((Ipv6Addr::UNSPECIFIED, insecure_redirect_port)).await?)
    };

    let primary_http_port = if insecure {
        http_port.unwrap_or(
            config
                .http_port(host.as_deref())
                .unwrap_or(STANDARD_HTTP_PORT),
        )
    } else {
        https_port.unwrap_or(
            config
                .https_port(host.as_deref())
                .unwrap_or(STANDARD_HTTPS_PORT),
        )
    };

    let primary_http_listener =
        TcpListener::bind((Ipv6Addr::UNSPECIFIED, primary_http_port)).await?;

    tracing::debug!("starting app...");
    app.start(
        host.as_deref(),
        primary_http_listener,
        insecure_redirect_listener,
        Some(proxy_listeners),
        if insecure {
            SecurityMode::Insecure
        } else {
            SecurityMode::Secure(
                Path::new(&app_dir).join(&domain).join("certs"),
                provision.clone(),
            )
        },
        None,
        None,
        shutdown_signal,
        false,
    )
    .await
}
