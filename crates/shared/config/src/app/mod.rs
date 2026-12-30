// Copyright (C) 2026 The Ordinary Authors.
//
// SPDX-License-Identifier: BSD-3-Clause

mod assets;
mod cache;
mod database;
mod extension;
mod function;
mod http;
mod middleware;
mod redirects;
pub mod tcp;
mod validate;

use crate::COMMIT_HASH;
pub use crate::TlsConfig;
use crate::extension::native::NATIVE_HTTP_CONFIG;
pub use crate::secrets::*;
use crate::{
    APP_BUILD_LOCK_FILENAME, APP_CONFIG_JSON_FILENAME, APP_CONFIG_TOML_FILENAME,
    APP_DEPLOY_LOCK_FILENAME, AuthConfig, Bindgen, ErrorConfig, HostExtensionConfig,
    LOCKFILES_DIRNAME, LanguageToolchain, LoggingConfig, MetricsConfig, NATIVE_REGISTRY,
    ORDINARY_DIRNAME, OrdinaryHostConfig, OrdinaryHostLimits, STANDARD_HTTP_PORT,
    STANDARD_HTTPS_PORT, TlsSource, TopLevelLifecycle, check_config_against_limits, exec_script,
};
use anyhow::bail;
pub use assets::*;
pub use cache::*;
pub use database::*;
pub use extension::*;
use fs_err::create_dir_all;
pub use function::*;
use hashbrown::{HashMap, HashSet};
pub use http::*;
pub use middleware::*;
use ordinary_types::Kind;
pub use redirects::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
pub use tcp::*;
use tracing::instrument;
use url::Url;
use validate::validate;

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone, Default)]
pub struct ParentHostConfig {
    /// Domain name for the application to be run from the
    /// deployment environment.
    pub domain: String,
    /// additional domains with an ALIAS record
    /// pointing at the primary `OrdinaryConfig::domain`.
    ///
    /// add a TXT record in the following format:
    ///`ordinary=your.config.domain`
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub cnames: Option<Vec<String>>,
    /// specify which of the `domain` or `cnames` is
    /// the "canonical" location.
    ///
    /// this is useful for [indexing](https://developers.google.com/search/docs/crawling-indexing/consolidate-duplicate-urls)
    /// and situations where you want to display the primary
    /// URL as text on the page itself (i.e. pick one of `example.some.host`, `example.com`, and `www.example.com`).
    ///
    /// defaults to `domain` if `cnames` is empty. defaults to first `cname` in list if `cnames`
    /// are not empty.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub canonical: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub http_port: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub https_port: Option<u16>,

    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub tls: Option<TlsConfig>,
}

#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone, Default)]
pub enum ConfigFormat {
    Json,
    #[default]
    Toml,
}

#[cfg(feature = "cli")]
impl std::fmt::Display for ConfigFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Json => write!(f, "json"),
            Self::Toml => write!(f, "toml"),
        }
    }
}

#[cfg(feature = "cli")]
impl clap::ValueEnum for ConfigFormat {
    fn value_variants<'a>() -> &'a [Self] {
        &[Self::Json, Self::Toml]
    }

    fn to_possible_value(&self) -> Option<clap::builder::PossibleValue> {
        match self {
            Self::Json => Some(clap::builder::PossibleValue::new("json")),
            Self::Toml => Some(clap::builder::PossibleValue::new("toml")),
        }
    }
}

/// Config definition for an Ordinary Application
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "docs", derive(schemars::JsonSchema))]
#[derive(Deserialize, Serialize, Debug, Clone, Default)]
pub struct OrdinaryAppConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub generator: Option<String>,

    #[serde(skip)]
    pub format: ConfigFormat,
    #[serde(skip)]
    pub opened_from_path: Option<PathBuf>,

    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub lifecycle: Option<TopLevelLifecycle>,

    /// Version of the site build.
    pub version: String,
    /// list of email addresses that can be used to contact
    /// the application owner or administrators.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub contacts: Option<Vec<String>>,

    pub hosts: BTreeMap<String, ParentHostConfig>,

    /// configurations for host extensions the app will depend on.
    ///
    /// `{ [alias: string]: AppExtensionConfig }`
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub extensions: Option<BTreeMap<String, AppExtensionConfig>>,

    #[serde(skip)]
    #[serde(default)]
    pub internal_canonical: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub http: Option<HttpConfig>,

    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub tcp: Option<TcpConfig>,

    #[serde(skip)]
    #[serde(default)]
    pub internal_middlewares: Option<HashMap<String, MiddlewareConfig>>,

    /// whether contacts should be hidden (defaults to `true`)
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub hide_contacts: Option<bool>,

    /// Storage size in bytes (rounded up to nearest OS page size).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default = "OrdinaryAppConfig::default_storage_size")]
    pub storage_size: Option<u64>,

    /// When set to true, `{{ domain }}/.ordinary/schema`
    /// is not addressable.
    ///
    /// Note: this can break applications which depend on
    /// flags, and `function`/`template` query descriptors.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub hide_schema: Option<bool>,

    /// Include E2EE handler code in the client WASM.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub client_events: Option<bool>,

    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub logging: Option<LoggingConfig>,

    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub metrics: Option<MetricsConfig>,

    /// Configures error handling.
    ///
    /// Note: If not included just the error message will be
    /// sent back as text.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub error: Option<ErrorConfig>,
    /// Auth config for the Ordinary application.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub auth: Option<AuthConfig>,
    /// Global constants that can be accessed from functions
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub globals: Option<BTreeMap<String, String>>,
    /// Secrets that can be used by functions or extensions.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub secrets: Option<BTreeMap<String, Secret>>,
    /// Definitions for the models that will be stored in the Ordinary database.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub database: Option<DatabaseConfig>,
    /// IO, access and language configuration for functions that
    /// are compiled to and executed as WebAssembly modules.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub functions: Option<Vec<FunctionConfig>>,
    /// Specifies the asset directory and per-path configuration
    /// details for assets that require preprocessing (TypeScript, SCSS,
    /// JavaScript minification, etc.)
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub assets: Option<AssetsConfig>,
}

impl OrdinaryAppConfig {
    /// gets ordinary.json from project path and deserializes to struct.
    pub fn get(
        proj_path: impl AsRef<Path>,
        host: Option<&str>,
        load_refs: bool,
    ) -> anyhow::Result<OrdinaryAppConfig> {
        let json_path = proj_path.as_ref().join(APP_CONFIG_JSON_FILENAME);
        let toml_path = proj_path.as_ref().join(APP_CONFIG_TOML_FILENAME);

        let (path, format) = if json_path.exists() {
            (json_path, ConfigFormat::Json)
        } else if toml_path.exists() {
            (toml_path, ConfigFormat::Toml)
        } else {
            bail!("could not find 'ordinary.json' or 'ordinary.toml'")
        };

        // todo: switch to async
        let mut config_bytes = fs::read(&path)?;

        let mut config = match &format {
            ConfigFormat::Json => {
                match simd_json::from_slice::<OrdinaryAppConfig>(&mut config_bytes) {
                    Ok(config) => config,
                    Err(err) => bail!("{}: {err}", path.display()),
                }
            }
            ConfigFormat::Toml => toml_edit::de::from_slice::<OrdinaryAppConfig>(&config_bytes)?,
        };

        config.opened_from_path = Some(path);
        config.format = format;

        if load_refs {
            config.load_refs(proj_path.as_ref())?;
        }

        config.load_internal(host)?;

        if let Some(database_config) = config.database.as_mut() {
            database_config.models.sort_by_key(|m| m.idx);

            for model_config in &mut database_config.models {
                model_config.fields.sort_by_key(|m| m.idx);

                for field in &mut model_config.fields {
                    field.kind.sort_sub_fields();
                }
            }
        }

        Ok(config)
    }

    pub fn read_build(
        proj_path: impl AsRef<Path>,
        host: Option<&str>,
    ) -> anyhow::Result<OrdinaryAppConfig> {
        let lockfile = &proj_path
            .as_ref()
            .join(LOCKFILES_DIRNAME)
            .join(APP_BUILD_LOCK_FILENAME);

        if !lockfile.exists() {
            let app_config = OrdinaryAppConfig::get(proj_path.as_ref(), host, true)?;
            app_config.validate(host)?;

            app_config.generate_lockfiles(proj_path)?;
        }

        let mut config_json = fs::read(lockfile)?;
        let mut app_config = simd_json::from_slice::<OrdinaryAppConfig>(&mut config_json)?;
        app_config.validate(host)?;
        app_config.load_internal(host)?;

        Ok(app_config)
    }

    pub fn read_deploy(
        proj_path: impl AsRef<Path>,
        host: Option<&str>,
    ) -> anyhow::Result<OrdinaryAppConfig> {
        let lockfile = &proj_path
            .as_ref()
            .join(LOCKFILES_DIRNAME)
            .join(APP_DEPLOY_LOCK_FILENAME);

        if !lockfile.exists() {
            let app_config = OrdinaryAppConfig::get(proj_path.as_ref(), host, true)?;
            app_config.validate(host)?;

            app_config.generate_lockfiles(proj_path)?;
        }

        let mut config_json = fs::read(lockfile)?;
        let mut app_config = simd_json::from_slice::<OrdinaryAppConfig>(&mut config_json)?;
        app_config.validate(host)?;
        app_config.load_internal(host)?;

        Ok(app_config)
    }

    pub fn read_server(
        proj_path: impl AsRef<Path>,
        host: Option<&str>,
    ) -> anyhow::Result<OrdinaryAppConfig> {
        let ordinary_json = &proj_path.as_ref().join(APP_CONFIG_JSON_FILENAME);
        let mut config_json = fs::read(ordinary_json)?;

        let mut app_config = simd_json::from_slice::<OrdinaryAppConfig>(&mut config_json)?;
        app_config.validate(host)?;
        app_config.load_internal(host)?;

        Ok(app_config)
    }

    pub fn add_generator(&mut self) {
        #[cfg(target_os = "macos")]
        let os = "macOS";
        #[cfg(target_os = "linux")]
        let os = "Linux";
        #[cfg(target_os = "freebsd")]
        let os = "FreeBSD";
        #[cfg(target_os = "netbsd")]
        let os = "NetBSD";
        #[cfg(all(
            unix,
            not(target_os = "macos"),
            not(target_os = "linux"),
            not(target_os = "freebsd"),
            not(target_os = "netbsd")
        ))]
        let os = "Unix";
        #[cfg(all(
            not(unix),
            not(target_os = "macos"),
            not(target_os = "linux"),
            not(target_os = "freebsd"),
            not(target_os = "netbsd")
        ))]
        let os = "";

        if os.is_empty() {
            self.generator = Some(format!(
                "ordinary/{}+git.{COMMIT_HASH}",
                env!("CARGO_PKG_VERSION")
            ));
        } else {
            self.generator = Some(format!(
                "ordinary/{}+git.{COMMIT_HASH} ({os})",
                env!("CARGO_PKG_VERSION")
            ));
        }
    }

    pub fn generate_lockfiles(&self, proj_path: impl AsRef<Path>) -> anyhow::Result<()> {
        let dot_lockfiles = &proj_path.as_ref().join(LOCKFILES_DIRNAME);
        create_dir_all(dot_lockfiles)?;

        let mut for_build = self.clone();
        for_build.add_generator();

        let ordinary_dot_build = serde_json::to_string_pretty(&for_build)?;

        let mut for_send = self.for_send()?;
        for_send.add_generator();

        let ordinary_dot_deploy = serde_json::to_string_pretty(&for_send)?;

        fs_err::write(
            dot_lockfiles.join(APP_BUILD_LOCK_FILENAME),
            ordinary_dot_build.as_bytes(),
        )?;
        fs_err::write(
            dot_lockfiles.join(APP_DEPLOY_LOCK_FILENAME),
            ordinary_dot_deploy.as_bytes(),
        )?;

        Ok(())
    }

    /// `contacts` emails prefixed with "mailto:"
    #[must_use]
    pub fn acme_contacts(&self) -> Vec<String> {
        self.contacts
            .as_ref()
            .unwrap_or(&vec![])
            .iter()
            .map(|c| format!("mailto:{c}"))
            .collect::<Vec<String>>()
    }

    /// returns primary app domain as well as CNAMEs.
    ///
    /// does not include proxy domains.
    #[must_use]
    pub fn all_domains(&self, host: Option<&str>) -> Vec<String> {
        let mut domains = self.cnames(host).unwrap_or_default();

        if let Ok(domain) = self.domain(host) {
            domains.push(domain);
        }

        domains
    }

    #[must_use]
    pub fn app_tls(&self, host: Option<&str>) -> Option<&TlsConfig> {
        if let Some(host) = &self.host(host)
            && let Some(parent_host_config) = self.hosts.get(host)
        {
            return parent_host_config.tls.as_ref();
        }

        None
    }

    /// `(key_name, cert_name)`
    #[must_use]
    pub fn app_tls_from_secrets(&self, host: Option<&str>) -> Option<(String, String)> {
        if let Some(tls) = self.app_tls(host)
            && let TlsSource::Secrets {
                key_name,
                cert_name,
            } = &tls.source
            && let Some(secrets) = &self.secrets
        {
            let key_secret = secrets.get(key_name)?;
            let cert_secret = secrets.get(cert_name)?;

            if key_secret.visibility != SecretVisibility::Tls
                || cert_secret.visibility != SecretVisibility::Tls
            {
                return None;
            }

            return Some((key_name.clone(), cert_name.clone()));
        }

        None
    }

    /// `(key_path, cert_path)`
    #[must_use]
    pub fn app_tls_from_fs(&self, host: Option<&str>) -> Option<(PathBuf, PathBuf)> {
        if let Some(tls) = self.app_tls(host)
            && let TlsSource::FileSystem {
                key_path,
                cert_path,
            } = &tls.source
        {
            return Some((
                Path::new(key_path).to_path_buf(),
                Path::new(cert_path).to_path_buf(),
            ));
        }

        None
    }

    /// `directory`
    #[must_use]
    pub fn app_tls_from_acme(&self, host: Option<&str>) -> Option<Url> {
        if let Some(tls) = self.app_tls(host)
            && let TlsSource::Acme { directory, .. } = &tls.source
        {
            return Some(directory.to_url());
        }

        None
    }

    /// `(key_name, cert_name)`
    #[must_use]
    pub fn proxy_tls_from_secrets(&self, domain: &str) -> Option<(String, String)> {
        if let Some(http) = &self.http
            && let Some(proxies) = &http.proxies
            && let Some(secrets) = &self.secrets
        {
            for proxy in proxies {
                if let Some(proxy_domain) = &proxy.domain
                    && proxy_domain == domain
                    && let Some(tls) = &proxy.tls
                    && let TlsSource::Secrets {
                        key_name,
                        cert_name,
                    } = &tls.source
                {
                    let key_secret = secrets.get(key_name)?;
                    let cert_secret = secrets.get(cert_name)?;

                    if key_secret.visibility != SecretVisibility::Tls
                        || cert_secret.visibility != SecretVisibility::Tls
                    {
                        return None;
                    }

                    return Some((key_name.clone(), cert_name.clone()));
                }
            }
        }

        None
    }

    /// `(key_path, cert_path)`
    #[must_use]
    pub fn proxy_tls_from_fs(&self, domain: &str) -> Option<(PathBuf, PathBuf)> {
        if let Some(http) = &self.http
            && let Some(proxies) = &http.proxies
        {
            for proxy in proxies {
                if let Some(proxy_domain) = &proxy.domain
                    && proxy_domain == domain
                    && let Some(tls) = &proxy.tls
                    && let TlsSource::FileSystem {
                        key_path,
                        cert_path,
                    } = &tls.source
                {
                    return Some((
                        Path::new(key_path).to_path_buf(),
                        Path::new(cert_path).to_path_buf(),
                    ));
                }
            }
        }

        None
    }

    /// `directory`
    #[must_use]
    pub fn proxy_tls_from_acme(&self, domain: &str) -> Option<Url> {
        if let Some(http) = &self.http
            && let Some(proxies) = &http.proxies
        {
            for proxy in proxies {
                if let Some(proxy_domain) = &proxy.domain
                    && proxy_domain == domain
                    && let Some(tls) = &proxy.tls
                    && let TlsSource::Acme { directory, .. } = &tls.source
                {
                    return Some(directory.to_url());
                }
            }
        }

        None
    }

    pub fn host(&self, host: Option<&str>) -> Option<String> {
        if let Some(host) = host
            && !host.is_empty()
        {
            Some(host.to_string())
        } else {
            self.hosts
                .keys()
                .cloned()
                .collect::<Vec<_>>()
                .first()
                .map(ToOwned::to_owned)
        }
    }

    pub fn domain(&self, host: Option<&str>) -> anyhow::Result<String> {
        if let Some(host) = &self.host(host) {
            if let Some(parent_host_config) = self.hosts.get(host) {
                Ok(parent_host_config.domain.clone())
            } else {
                bail!("no host config on app for {host}");
            }
        } else {
            bail!("no hosts on app config");
        }
    }

    #[must_use]
    pub fn canonical(&self, host: Option<&str>) -> Option<String> {
        if let Some(host) = &self.host(host) {
            if let Some(parent_host_config) = self.hosts.get(host) {
                parent_host_config.canonical.clone()
            } else {
                None
            }
        } else {
            None
        }
    }

    #[must_use]
    pub fn cnames(&self, host: Option<&str>) -> Option<Vec<String>> {
        if let Some(host) = &self.host(host) {
            if let Some(parent_host_config) = self.hosts.get(host) {
                parent_host_config.cnames.clone()
            } else {
                None
            }
        } else {
            None
        }
    }

    #[must_use]
    pub fn http_port(&self, host: Option<&str>) -> u16 {
        let port = if let Some(host) = &self.host(host)
            && let Some(parent_host_config) = self.hosts.get(host)
        {
            parent_host_config.http_port
        } else {
            None
        };

        port.unwrap_or(STANDARD_HTTP_PORT)
    }

    #[must_use]
    pub fn https_port(&self, host: Option<&str>) -> u16 {
        let port = if let Some(host) = &self.host(host)
            && let Some(parent_host_config) = self.hosts.get(host)
        {
            parent_host_config.https_port
        } else {
            None
        };

        port.unwrap_or(STANDARD_HTTPS_PORT)
    }

    #[must_use]
    pub fn tls(&self, host: Option<&str>) -> Option<TlsConfig> {
        if let Some(host) = &self.host(host)
            && let Some(parent_host_config) = self.hosts.get(host)
        {
            return parent_host_config.tls.clone();
        }

        None
    }

    pub fn host_extensions(
        &self,
        data_dir: impl AsRef<Path>,
    ) -> BTreeMap<String, HostExtensionConfig> {
        let mut map = BTreeMap::new();

        if let Some(extensions) = &self.extensions {
            for (alias, config) in extensions {
                let name = config.name(alias.clone());

                if config.registry == NATIVE_REGISTRY {
                    #[expect(clippy::single_match_else)]
                    match name.as_str() {
                        "http" => {
                            map.insert(alias.clone(), NATIVE_HTTP_CONFIG.clone());
                        }
                        _ => tracing::warn!("unknown native extension '{name}'"),
                    }
                } else {
                    let path = data_dir.as_ref().join("hosts").join(&config.registry);

                    if let Ok(host_config) = OrdinaryHostConfig::get(&path, false) {
                        if let Some(ext_config) = host_config
                            .extensions
                            .iter()
                            .find(|ext| ext.name == Some(name.clone()))
                        {
                            map.insert(alias.clone(), ext_config.clone());
                        }
                    } else {
                        // todo: fetch the remote config
                        tracing::warn!(path = %path.display(), "could not find registry locally. need to refetch");
                    }
                }
            }
        }

        map
    }

    pub fn write(&self, proj_path: impl AsRef<Path>) -> anyhow::Result<()> {
        if !proj_path.as_ref().exists() {
            fs::create_dir_all(&proj_path)?;
        }

        let (path, content) = match &self.format {
            ConfigFormat::Json => (
                proj_path.as_ref().join(APP_CONFIG_JSON_FILENAME),
                serde_json::to_string_pretty(self)?,
            ),
            ConfigFormat::Toml => (
                proj_path.as_ref().join(APP_CONFIG_TOML_FILENAME),
                toml_edit::ser::to_string_pretty(self)?,
            ),
        };

        fs::write(path, content.as_bytes())?;

        Ok(())
    }

    fn load_refs(&mut self, proj_path: impl AsRef<Path>) -> anyhow::Result<()> {
        if let Some(functions) = self.functions.as_mut() {
            Self::load_function_refs(proj_path, functions)?;
        }

        Ok(())
    }

    fn load_function_refs(
        proj_path: impl AsRef<Path>,
        function_configs: &mut Vec<FunctionConfig>,
    ) -> anyhow::Result<()> {
        for base_function_config in function_configs {
            if let Some(reference) = &base_function_config.r#ref {
                let mut ref_function_config =
                    OrdinaryAppConfig::get_fn_conf(&proj_path, reference)?;

                ref_function_config.load_bindgen();

                ref_function_config
                    .r#ref
                    .clone_from(&base_function_config.r#ref);

                if let Some(name) = &base_function_config.name {
                    ref_function_config.name = Some(name.clone());
                }

                if let Some(timeout) = base_function_config.timeout {
                    ref_function_config.timeout = Some(timeout);
                }

                *base_function_config = ref_function_config;
            } else {
                base_function_config.load_bindgen();
            }
        }

        Ok(())
    }

    #[expect(clippy::missing_panics_doc)]
    pub fn get_fn_conf(
        proj_path: impl AsRef<Path>,
        ref_path: impl AsRef<Path>,
    ) -> anyhow::Result<FunctionConfig> {
        let config_path = proj_path.as_ref().join(ref_path);
        let mut config_bytes = fs_err::read(&config_path)?;

        let extension = config_path
            .extension()
            .map_or(Some("json"), |ext| ext.to_str())
            .expect("should not fail");

        let ref_function_config = match extension {
            "json" => simd_json::from_slice::<FunctionConfig>(config_bytes.as_mut_slice())?,
            "toml" => toml_edit::de::from_slice::<FunctionConfig>(&config_bytes)?,
            _ => bail!("invalid file extension {extension}"),
        };

        Ok(ref_function_config)
    }

    #[must_use]
    pub fn database_model_map(&self) -> HashMap<String, DatabaseModelConfig> {
        let mut model_map = HashMap::new();

        let mut database_config = self.database.clone();

        if let Some(database_config) = database_config.as_mut() {
            database_config.models.sort_by_key(|m| m.idx);

            for model_config in &mut database_config.models {
                model_config.fields.sort_by_key(|m| m.idx);

                for field in &mut model_config.fields {
                    field.kind.sort_sub_fields();
                }
            }
        }

        if let Some(database_config) = database_config {
            for model_config in &database_config.models {
                model_map.insert(model_config.name.clone(), model_config.clone());
            }
        }

        model_map
    }

    pub fn load_internal(&mut self, host: Option<&str>) -> anyhow::Result<()> {
        self.internal_canonical = Some(
            self.canonical(host).unwrap_or(
                self.cnames(host)
                    .unwrap_or_default()
                    .first()
                    .map(ToOwned::to_owned)
                    .unwrap_or(self.domain(host)?),
            ),
        );

        self.load_internal_middlewares();
        self.load_internal_compression();
        self.load_internal_content_types();

        Ok(())
    }

    fn load_internal_middlewares(&mut self) {
        if let Some(http_config) = &self.http
            && let Some(middlewares) = &http_config.middlewares
        {
            let mut map = HashMap::new();

            for middleware in middlewares {
                map.insert(middleware.name.clone(), middleware.clone());
            }

            self.internal_middlewares = Some(map);
        }
    }

    fn load_internal_compression(&mut self) {
        if let Some(assets) = self.assets.as_mut()
            && let Some(precompression) = &assets.precompression
        {
            assets.internal_precompression = Some(precompression.get_list());
        }

        if let Some(http_config) = self.http.as_mut()
            && let Some(http_routes) = http_config.handlers.as_mut()
        {
            for http_route in http_routes {
                if let Some(http_config) = http_route.config.as_mut()
                    && let Some(http_cache) = http_config.cache.as_mut()
                    && let Some(stored_cache) = http_cache.stored.as_mut()
                    && let Some(compression) = &stored_cache.compression
                {
                    stored_cache.internal_compressions = Some(compression.get_list());
                }
            }
        }
    }

    fn load_internal_content_types(&mut self) {
        if let Some(http_config) = self.http.as_mut()
            && let Some(http_routes) = http_config.handlers.as_mut()
        {
            for http_route in http_routes {
                if let Some(http_config) = http_route.config.as_mut()
                    && let Some(http_cache) = http_config.cache.as_mut()
                    && let Some(stored_cache) = http_cache.stored.as_mut()
                {
                    stored_cache.internal_content_types = Some(
                        stored_cache
                            .content_types
                            .clone()
                            .unwrap_or(Vec::from(["text/html".into(), "application/json".into()])),
                    );
                }
            }
        }
    }

    #[must_use]
    pub fn get_middlewares(&self, middleware_names: &Vec<String>) -> Option<Vec<MiddlewareConfig>> {
        let mut middleware_configs = vec![];

        if let Some(middleware_map) = &self.internal_middlewares {
            for middleware in middleware_names {
                if let Some(middleware_config) = middleware_map.get(middleware) {
                    middleware_configs.push(middleware_config.clone());
                }
            }
        }

        if !middleware_configs.is_empty() {
            return Some(middleware_configs);
        }

        None
    }

    /// gets ordinary.json from project path, deserializes to struct and
    /// strips out all client-only values.
    pub fn for_send(&self) -> anyhow::Result<OrdinaryAppConfig> {
        // todo: remove the hosts that this is not being sent for

        let mut config = self.clone();

        config.lifecycle = None;

        if let Some(assets) = config.assets.as_mut() {
            assets.dir_path = None;
        }

        if let Some(function_configs) = config.functions.as_mut() {
            for function_config in function_configs {
                function_config.r#ref = None;

                function_config.build = None;
                function_config.bin = None;
                function_config.bindgen = None;
            }
        }

        Ok(config)
    }

    pub fn add_model(path: impl AsRef<Path>, name: &str, uuid: Option<&str>) -> anyhow::Result<()> {
        let mut app_config = OrdinaryAppConfig::get(&path, None, false)?;
        let mut database_config = app_config.database.clone().unwrap_or_default();

        let next_idx = database_config.models.len();

        if next_idx > 256 {
            bail!("cannot support more than 256 models for a single database");
        }

        database_config.models.push(DatabaseModelConfig {
            idx: u8::try_from(next_idx)?,
            name: name.to_string(),
            fields: vec![],
            uuid: match uuid {
                Some(uuid) => match uuid {
                    "v4" => Some(UuidVersion::V4),
                    "v7" => Some(UuidVersion::V7),
                    _ => bail!("invalid UUID version"),
                },
                None => None,
            },
        });

        app_config.database = Some(database_config);

        app_config.write(path)?;

        Ok(())
    }

    #[expect(clippy::similar_names)]
    pub fn add_fn(
        path: impl AsRef<Path>,
        name: &str,
        toolchain: &LanguageToolchain,
    ) -> anyhow::Result<(FunctionConfig, FunctionConfig, PathBuf, PathBuf)> {
        let app_config_read = OrdinaryAppConfig::get(&path, None, true)?;
        app_config_read.validate(None)?;
        app_config_read.check_function_name_exists(name)?;

        let functions_dir = path.as_ref().join("functions");
        let function_dir = functions_dir.join(name);
        let function_hidden_dir = function_dir.join(ORDINARY_DIRNAME).join(name);

        let function_json_path = function_dir.join("function.json");
        let function_toml_path = function_dir.join("function.toml");

        if function_dir.exists() || function_json_path.exists() || function_toml_path.exists() {
            bail!("function already exists");
        }

        create_dir_all(&function_hidden_dir)?;

        let function_config = FunctionConfig {
            bindgen: Some(Bindgen::V1Rust),
            toolchain: Some(toolchain.clone()),
            name: Some(name.to_owned()),
            input: Some(Kind::String),
            output: Some(Kind::String),
            ..Default::default()
        };

        let (write_path, ref_path, content) = match app_config_read.format {
            ConfigFormat::Json => (
                function_json_path,
                format!("functions/{name}/function.json"),
                serde_json::to_string_pretty(&function_config)?,
            ),
            ConfigFormat::Toml => (
                function_toml_path,
                format!("functions/{name}/function.toml"),
                toml_edit::ser::to_string_pretty(&function_config)?,
            ),
        };

        fs_err::write(write_path, content.as_bytes())?;

        let ref_config = FunctionConfig {
            r#ref: Some(ref_path),
            ..Default::default()
        };

        let mut app_config_write = OrdinaryAppConfig::get(&path, None, false)?;

        if let Some(function_configs) = app_config_write.functions.as_mut() {
            function_configs.push(ref_config.clone());
        } else {
            app_config_write.functions = Some(vec![ref_config.clone()]);
        }

        app_config_write.write(path)?;

        Ok((
            function_config,
            ref_config,
            function_dir,
            function_hidden_dir,
        ))
    }

    pub fn remove_fn(path: impl AsRef<Path>, name: &str) -> anyhow::Result<()> {
        let read_config = OrdinaryAppConfig::get(&path, None, true)?;
        read_config.validate(None)?;

        let Some(function_configs) = read_config.functions else {
            bail!("no functions in config")
        };

        let Some(function_config) = function_configs
            .iter()
            .find(|fc| fc.name_validated() == name)
        else {
            bail!("no function with name '{name}'");
        };

        let mut app_config_write = OrdinaryAppConfig::get(&path, None, false)?;

        if let Some(function_ref) = &function_config.r#ref
            && let Some(parent) = path.as_ref().join(function_ref).parent()
        {
            fs_err::remove_dir_all(parent)?;

            if let Some(function_configs) = app_config_write.functions.as_mut() {
                let new_function_configs = function_configs
                    .iter()
                    .filter(|fc| fc.r#ref.as_ref() != Some(function_ref))
                    .cloned()
                    .collect::<Vec<_>>();

                *function_configs = new_function_configs;
            }
        } else if let Some(function_configs) = app_config_write.functions.as_mut() {
            let new_function_configs = function_configs
                .iter()
                .filter(|fc| fc.name != Some(name.to_string()))
                .cloned()
                .collect::<Vec<_>>();

            *function_configs = new_function_configs;
        }

        app_config_write.write(path)?;

        Ok(())
    }

    /// check that all configuration values are internally consistent
    /// and no non-existent properties or fields are used.
    #[instrument(skip_all, err, level = "debug")]
    pub fn validate(&self, host: Option<&str>) -> anyhow::Result<()> {
        validate(self, host)
    }

    // defaults
    #[must_use]
    pub fn default_storage_size() -> Option<u64> {
        Some(5_000_000)
    }
    // end defaults

    /// Check that all the configuration properties are within API specified
    /// limits.
    ///
    /// Note: privileged domains are not subject to limitations checks.
    pub fn check_config_against_limits(
        &self,
        host: Option<&str>,
        limits: &OrdinaryHostLimits,
        privileged_domains: &HashSet<String>,
    ) -> anyhow::Result<()> {
        check_config_against_limits(self, host, limits, privileged_domains)
    }

    pub fn exec_script(
        proj_path: &Path,
        argument: &Option<String>,
        name: &str,
        when: &str,
        scripts: &Vec<Vec<String>>,
    ) -> anyhow::Result<()> {
        let span = tracing::info_span!("lifecycle", %when, %name);

        span.in_scope(|| {
            exec_script(proj_path, argument, scripts)?;
            anyhow::Ok(())
        })
    }

    pub fn check_function_name_exists(&self, name: &str) -> anyhow::Result<()> {
        if let Some(function_configs) = &self.functions {
            for function_config in function_configs {
                if function_config.name.as_deref() == Some(name) {
                    bail!("function with name {name} already exists");
                }
            }
        }

        Ok(())
    }
}
