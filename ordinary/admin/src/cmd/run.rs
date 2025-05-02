use std::{path::Path, sync::Arc};

use skyhook::{App, AppConfig};
use tokio::net::TcpListener;

pub async fn run(path: &String) -> Result<(), Box<dyn std::error::Error>> {
    let path = Path::new(path);
    std::env::set_current_dir(path)?;

    let config_str = std::fs::read_to_string("./ordinary.toml")?;

    let config: AppConfig = toml::from_str(&config_str).unwrap();
    let name = config.domain.clone();

    let app = Arc::new(App::new(config.clone())?);

    let app_clone = app.clone();

    if let Some(assets) = config.assets {
        let parent_path = Path::new(&assets.dir_path);

        crate::utils::traverse(&parent_path, &|entry| {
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

    // let client_js = std::fs::read("./.ordinary/gen/client/wasm/client.js")?;
    // let client_wasm = std::fs::read("./.ordinary/gen/client/wasm/client_bg.wasm")?;

    // app_clone.put_asset("wasm/client.js", &client_js)?;
    // app_clone.put_asset("wasm/client_bg.wasm", &client_wasm)?;

    if let Some(extensions) = config.extensions {
        for (i, config) in extensions.iter().enumerate() {
            if i <= 255 {
                let path =
                    Path::new(&config.dir_path).join("target/wasm32-wasip1/release/extension.wasm");
                let extension_bytes = std::fs::read(path)?;

                app_clone.put_artifact(
                    i as u8,
                    stewball::ArtifactKind::Extension,
                    &extension_bytes,
                )?;
            }
        }
    }

    // if let Some(templates) = config.templates {
    //     for (i, config) in templates.iter().enumerate() {
    //         if i <= 255 {
    //             let path = Path::new(&format!("./.ordinary/gen/server/{}", &config.name))
    //                 .join("target/wasm32-wasip1/release/template.wasm");
    //             let extension_bytes = std::fs::read(path)?;

    //             app_clone.put_artifact(
    //                 i as u8,
    //                 stewball::ArtifactKind::Template,
    //                 &extension_bytes,
    //             )?;
    //         }
    //     }
    // }

    let listener = TcpListener::bind(format!("0.0.0.0:8081")).await.unwrap();

    println!(
        "{} running on port: {}",
        name,
        listener.local_addr().unwrap()
    );

    app.start(listener).await?;

    Ok(())
}
