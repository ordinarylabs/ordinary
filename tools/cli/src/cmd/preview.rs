use std::{
    fs::{DirEntry, read_to_string},
    path::Path,
    sync::Arc,
};

use cbwaw::{DefaultCipherSuite, OsRng, ServerSetup};
use configinator::AppConfig;
use skyhook::App;
use tokio::net::TcpListener;

pub async fn preview(path: &String) -> Result<(), Box<dyn std::error::Error>> {
    let path = Path::new(path);

    let config_str = std::fs::read_to_string(path.join("./ordinary.json"))?;

    let config: AppConfig = serde_json::from_str(&config_str).unwrap();
    let name = config.domain.clone();

    // todo: check for existing for the domain
    let mut rng = OsRng;
    let opaque = ServerSetup::<DefaultCipherSuite>::new(&mut rng);
    let serialized_opaque = opaque.serialize();

    // todo: check for existing for the domain
    let signing_key = ed25519_dalek::SigningKey::generate(&mut rng);
    let verifying_key = signing_key.verifying_key();

    let app = Arc::new(App::new(
        config.clone(),
        &serialized_opaque,
        [0u8; 32], // todo: replace
        signing_key.to_bytes(),
        verifying_key.to_bytes(),
        [0u8; 32], // todo: replace
    )?);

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

    let client_js = std::fs::read(path.join("./.ordinary/gen/client/wasm/client.js"))?;
    let client_wasm = std::fs::read(path.join("./.ordinary/gen/client/wasm/client_bg.wasm"))?;

    app_clone.put_asset("wasm/client.js", &client_js)?;
    app_clone.put_asset("wasm/client_bg.wasm", &client_wasm)?;

    if let Some(actions) = config.actions {
        // todo: this should be based on an idx property
        for (i, config) in actions.iter().enumerate() {
            if i <= 255 {
                let path = path
                    .join(&config.dir_path)
                    .join("target/wasm32-wasip1/release/action.wasm");
                let action_bytes = std::fs::read(path)?;

                app_clone.put_artifact(i as u8, stewball::ArtifactKind::Action, &action_bytes)?;
            }
        }
    }

    if let Some(templates) = config.templates {
        for config in templates {
            let path = path
                .join(&format!("./.ordinary/gen/server/{}", &config.name))
                .join("target/wasm32-wasip1/release/template.wasm");
            let template_bytes = std::fs::read(path)?;

            app_clone.put_artifact(
                config.idx,
                stewball::ArtifactKind::Template,
                &template_bytes,
            )?;
        }
    }

    let listener = TcpListener::bind(format!("0.0.0.0:8081")).await.unwrap();

    println!(
        "{} running on port: {}",
        name,
        listener.local_addr().unwrap()
    );

    app.start(listener).await?;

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
