use std::{
    fs::{DirEntry, File, read_to_string},
    io::Write,
    path::Path,
    process::Command,
    sync::Arc,
};

use cbwaw::Auth;
use configinator::AppConfig;
use skyhook::App;
use stewball::saferlmdb::{self, EnvBuilder};
use tokio::net::TcpListener;

pub async fn preview(path: &String) -> Result<(), Box<dyn std::error::Error>> {
    let path = Path::new(path);

    let config_str = std::fs::read_to_string(path.join("./ordinary.json"))?;

    let config: AppConfig = serde_json::from_str(&config_str).unwrap();

    let store_path = format!("./.ordinary/{}/store", config.domain);

    std::fs::create_dir_all(&store_path)?;

    let env = Arc::new(unsafe {
        let mut env_builder = EnvBuilder::new().unwrap();
        env_builder.set_maxreaders(126).unwrap();
        env_builder.set_mapsize(16384 * 2560).unwrap();
        env_builder.set_maxdbs(10).unwrap();
        env_builder
            .open(&store_path, saferlmdb::open::Flags::empty(), 0o600)
            .unwrap()
    });

    let encryption_key = [0u8; 32];

    let auth = Arc::new(Auth::new(
        config.domain.clone(),
        config.auth.clone(),
        encryption_key,
        env.clone(),
    )?);

    let storage = Arc::new(stewball::Storage::new(
        if let Some(models) = &config.models {
            models.clone()
        } else {
            vec![]
        },
        if let Some(content) = &config.content {
            content.definitions.clone()
        } else {
            vec![]
        },
        [0u8; 32], // todo: replace with a kdf from the encryption key above
        env.clone(),
    )?);

    let app = Arc::new(App::new(config.clone(), auth, storage)?);

    let app_clone = app.clone();

    if let Some(content) = config.content {
        let content_path = Path::new(&content.file_path);
        let objects_json = read_to_string(path.join(content_path))?;

        let objects: Vec<notatype::ContentObject> = serde_json::from_str(&objects_json)?;

        app.update_content(objects)?;
    }

    if let Some(assets) = config.assets {
        let parent_path = &path.join(&assets.dir_path);

        traverse(&parent_path, &|entry| {
            let path = entry.path();

            if let Ok(content) = std::fs::read(&path) {
                if let Ok(path) = path.strip_prefix(parent_path) {
                    if let Some(path) = path.to_str() {
                        if let Err(err) = app_clone.put_asset(path, &content) {
                            println!("{err}");
                        }
                    }
                }
            }
        })?;
    }

    let core_js = std::fs::read(path.join("./.ordinary/gen/client/js/core.js"))?;
    let js_client_js = std::fs::read(path.join("./.ordinary/gen/client/js/client.js"))?;
    let client_js = std::fs::read(path.join("./.ordinary/gen/client/wasm/client.js"))?;
    let client_wasm = std::fs::read(path.join("./.ordinary/gen/client/wasm/client_bg.wasm"))?;

    app.put_asset("js/core.js", &core_js)?;
    app.put_asset("js/client.js", &js_client_js)?;
    app.put_asset("wasm/client.js", &client_js)?;
    app.put_asset("wasm/client_bg.wasm", &client_wasm)?;

    if let Some(actions) = config.actions {
        for config in actions {
            let path = path
                .join(&config.dir_path)
                .join("target/wasm32-wasip1/release/action.wasm");
            let action_bytes = std::fs::read(path)?;

            app.set_action(config.idx, &action_bytes)?;
        }
    }

    if let Some(templates) = config.templates {
        for config in templates {
            let path = path
                .join(&format!("./.ordinary/gen/server/{}", &config.name))
                .join("target/wasm32-wasip1/release/template.wasm");
            let template_bytes = std::fs::read(path)?;

            app.set_template(config.idx, &template_bytes)?;
        }
    }

    let cert_dir_path = Path::new("./.ordinary").join(&config.domain).join("certs");

    std::fs::create_dir_all(&cert_dir_path)?;
    let curr_dir = std::env::current_dir()?;
    std::env::set_current_dir(&cert_dir_path)?;

    // todo: check for existing cert and only generate new if expired
    let mut config = File::create("config")?;
    config.write_all(
        b"[dn]
CN=localhost
[req]
distinguished_name = dn
[EXT]
subjectAltName=DNS:localhost
keyUsage=digitalSignature
extendedKeyUsage=serverAuth",
    )?;

    let output = Command::new("openssl")
        .args([
            "req",
            "-x509",
            "-out",
            "localhost.crt",
            "-keyout",
            "localhost.key",
            "-newkey",
            "rsa:2048",
            "-nodes",
            "-sha256",
            "-subj",
            "/CN=localhost",
            "-extensions",
            "EXT",
            "-config",
            "./config",
        ])
        .output()?;

    if !output.status.success() {
        tracing::error!(
            "failed to generate openssl certs for preview on localhost: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    } else {
        tracing::info!("open ssl certs successfully generated!")
    }

    std::env::set_current_dir(curr_dir)?;

    let listener = TcpListener::bind(format!("0.0.0.0:8081")).await.unwrap();
    app.start(
        listener,
        skyhook::SecurityMode::Secure(
            cert_dir_path.join("localhost.key"),
            cert_dir_path.join("localhost.crt"),
        ),
    )
    .await?;

    Ok(())
}

pub fn traverse(dir: &Path, cb: &dyn Fn(&DirEntry)) -> std::io::Result<()> {
    if dir.is_dir() {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                traverse(&path, cb)?;
            } else {
                cb(&entry);
            }
        }
    }
    Ok(())
}
