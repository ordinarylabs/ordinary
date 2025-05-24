use std::{collections::BTreeMap, env::set_current_dir, fs::File, io::Write, path::Path};

// use serde::Serialize;

mod generate;

use configinator::AppConfig;

const BASE_CLIENT: &'static str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/static/client.rs"));

pub fn build(path: &str) -> Result<(), Box<dyn std::error::Error>> {
    let start_dir = std::env::current_dir()?;

    let path = Path::new(path);
    std::env::set_current_dir(path)?;
    let project_dir = std::env::current_dir()?;

    let config_str = std::fs::read_to_string("./ordinary.json")?;
    let config: AppConfig = serde_json::from_str(&config_str).unwrap();

    // let mut serializer = flexbuffers::FlexbufferSerializer::new();
    // config.serialize(&mut serializer)?;

    // let flex = serializer.view();
    // println!("flex len {}", flex.len());

    // let json = serde_json::to_string_pretty(&config)?;
    // println!("json len {}", json);

    if let Some(actions) = config.actions.clone() {
        for config in actions {
            let path = project_dir.join(config.dir_path);
            std::env::set_current_dir(path)?;

            std::process::Command::new("cargo")
                .args(["build", "--target", "wasm32-wasip1", "--release"])
                .output()?;

            let action_bytes = std::fs::read("target/wasm32-wasip1/release/action.wasm")?;

            println!(
                "action '{}', lang: {:?}, size: {}",
                config.name,
                config.lang,
                action_bytes.len()
            );

            std::env::set_current_dir(&project_dir)?;
        }
    }

    let gen_dir_path = project_dir.join(".ordinary/gen");

    let client_dir_path = gen_dir_path.join("client");
    let server_dir_path = gen_dir_path.join("server");
    let templates_dir_path = gen_dir_path.join("templates");

    std::fs::create_dir_all(&client_dir_path)?;
    std::fs::create_dir_all(&server_dir_path)?;
    std::fs::create_dir_all(&templates_dir_path)?;

    let mut content_def_map = BTreeMap::new();

    if let Some(content) = config.content {
        for content_def in content.definitions {
            content_def_map.insert(content_def.name.clone(), content_def.clone());
        }
    }

    let mut model_config_map = BTreeMap::new();

    if let Some(models) = config.models {
        for model_config in models {
            model_config_map.insert(model_config.name.clone(), model_config.clone());
        }
    }

    let mut client_file = format!(
        r#"/// generated
use askama::Template;
{}
"#,
        BASE_CLIENT
    );

    if let Some(templates) = config.templates {
        for template_config in templates {
            if let Some(template_path) = &template_config.path {
                let path = project_dir.join(template_path);
                let template_str = std::fs::read_to_string(&path)?;

                println!(
                    "template '{}', mime: {}, size: {}",
                    &template_config.name,
                    &template_config.mime,
                    template_str.len()
                );

                let file_name = match path.extension() {
                    Some(ext) => match ext.to_str() {
                        Some(ext) => &format!("{}.{}", &template_config.name, ext),
                        None => &template_config.name,
                    },
                    None => &template_config.name,
                };

                let file_path = templates_dir_path.join(&file_name);
                let mut file = File::create(file_path)?;

                file.write_all(template_str.as_bytes())?;

                let mut global_vars = BTreeMap::new();

                if let Some(globals) = config.globals.clone() {
                    for global_var in globals {
                        global_vars.insert(global_var.name, global_var.value);
                    }
                }

                let (server, client) = crate::generate::template::generate_template_renderers(
                    file_name,
                    template_config.clone(),
                    &content_def_map,
                    &model_config_map,
                    global_vars,
                );

                client_file = format!("{}\n{}", client_file, client);

                // server
                std::fs::create_dir_all(server_dir_path.join(&template_config.name).join("src"))?;

                let server_main_rs = server_dir_path
                    .join(&template_config.name)
                    .join("src")
                    .join("main.rs");
                let mut server_main_rs_file = File::create(server_main_rs)?;
                server_main_rs_file.write_all(server.as_bytes())?;

                let server_cargo = server_dir_path
                    .join(&template_config.name)
                    .join("Cargo.toml");
                let mut server_cargo_file = File::create(server_cargo)?;
                server_cargo_file.write_all(
                    format!(
                        r#"# generated
    [workspace]
    
    [package]
    name = "{}"
    edition = "2024"
    
    [dependencies]
    askama = "0.13.1"
    flexbuffers = "25.2.10"
    
    [profile.release]
    strip = true
    lto = true
    opt-level = 'z'
    codegen-units = 1
    
    [[bin]]
    path = "src/main.rs"
    name = "template"
                        "#,
                        template_config.name
                    )
                    .as_bytes(),
                )?;

                let server_askama = server_dir_path
                    .join(&template_config.name)
                    .join("askama.toml");
                let mut server_askama_file = File::create(server_askama)?;
                server_askama_file.write_all(
                    r#"# generated
    [general]
    dirs = ["../../templates"]
    "#
                    .as_bytes(),
                )?;

                let path = server_dir_path.join(&template_config.name);
                std::env::set_current_dir(path)?;

                std::process::Command::new("cargo")
                    .args(["build", "--target", "wasm32-wasip1", "--release"])
                    .output()?;

                let template_bytes = std::fs::read("target/wasm32-wasip1/release/template.wasm")?;

                println!(
                    "server template bin '{}', size: {}",
                    template_config.name,
                    template_bytes.len()
                );
            }

            std::env::set_current_dir(&project_dir)?;
        }
    }

    std::fs::create_dir_all(client_dir_path.join("src"))?;

    let client_lib_rs = client_dir_path.join("src").join("lib.rs");
    let mut client_lib_file = File::create(client_lib_rs)?;
    client_lib_file.write_all(client_file.as_bytes())?;

    let client_cargo = client_dir_path.join("Cargo.toml");
    let mut client_cargo_file = File::create(client_cargo)?;
    client_cargo_file.write_all(
        format!(
            r#"# generated
[workspace]

[package]
name = "client"
version = "0.0.0"
edition = "2024"

[dependencies]
wasm-bindgen = "0.2.100"
askama = "0.13.1"
cbwaw = {{ version = "0.3.3", default-features = false, features = ["client"] }}
bytes = "1.7.2"
flexbuffers = "25.2.10"

[dependencies.getrandom02] 
package = "getrandom"
version = "0.2.15"
features = ["js"]

[dependencies.getrandom03]
package = "getrandom"
version = "0.3.2"
features = ["wasm_js"]

[profile.release]
strip = true
lto = true
opt-level = 'z'
codegen-units = 1

[lib]
crate-type = ["cdylib", "rlib"]
                    "#
        )
        .as_bytes(),
    )?;

    let client_askama = client_dir_path.join("askama.toml");
    let mut client_askama_file = File::create(client_askama)?;
    client_askama_file.write_all(
        r#"# generated
[general]
dirs = ["../templates"]
"#
        .as_bytes(),
    )?;

    std::env::set_current_dir(&"./.ordinary/gen/client")?;

    // todo: print failed builds
    std::process::Command::new("wasm-pack")
        .args([
            "build",
            "--target",
            "web",
            "--release",
            "--out-dir",
            "./wasm",
            "--out-name",
            "client",
        ])
        .env("RUSTFLAGS", r#"--cfg getrandom_backend="wasm_js""#)
        .output()?;

    std::env::set_current_dir(&project_dir)?;

    let client_js = std::fs::read_to_string("./.ordinary/gen/client/wasm/client.js")?;

    let append_js = if let Some(actions) = config.actions {
        crate::generate::action::generate_action_callers(actions.clone())
    } else {
        crate::generate::action::generate_action_callers(vec![])
    };

    let final_js = format!("{}\n{}", client_js, append_js);

    let mut client_js_file = File::create("./.ordinary/gen/client/wasm/client.js")?;
    client_js_file.write_all(final_js.as_bytes())?;

    set_current_dir(start_dir)?;

    Ok(())
}
