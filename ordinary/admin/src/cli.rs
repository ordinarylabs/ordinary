use std::{
    collections::BTreeMap,
    fs::{DirEntry, File},
    io::Write,
    path::Path,
    sync::Arc,
};

use clap::{Parser, Subcommand};
use ordinary::{Admin, AdminClient, EnvConfig};
use skyhook::{App, AppConfig};
use tokio::net::TcpListener;

mod generate;

#[derive(Parser)]
#[command(version, about, long_about = None)]
#[command(propagate_version = true)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    Init {
        /// path where the environment should be created
        environment: String,
        port: String,
        /// admin password
        password: String,
    },
    Build {
        path: String,
    },
    Standalone {
        path: String,
    },
    Start {
        /// environment path
        environment: String,
    },

    // auth ops
    Login {
        domain: String,

        username: String,
        password: String,
        mfa_code: String,
    },
    Logout {
        domain: String,
    },

    // user ops
    // create, delete, list
    User {
        domain: String,

        #[command(subcommand)]
        command: UserSubcommands,
    },

    // app ops
    Deploy {
        domain: String,

        app: String,
    },
    List {
        domain: String,
    },
    Bridge {
        domain: String,

        app: String,
        remote: String,
    },
    Kill {
        domain: String,

        app: String,
    },
    Erase {
        domain: String,

        app: String,
    },

    Add {
        domain: String,

        app: String,
        plugin: String,
    },
    Install {
        domain: String,

        app: String,
        extension: String,
    },
    Upload {
        domain: String,

        app: String,
        template: String,
    },
    Write {
        domain: String,

        app: String,
        assets: String,
    },
}

// 1:1 relationship app -> group
// users get permissions per app
//
// group_uuid[0]app_uuid
// group_uuid[1-]user_uuid
#[derive(Clone)]
enum Permission {
    Admin,
    Write,
    Upload,
    Install,
    Add,
    Deploy,
    Bridge,
    Kill,
    Erase,
}

impl clap::ValueEnum for Permission {
    fn value_variants<'a>() -> &'a [Self] {
        &[
            Self::Admin,
            Self::Write,
            Self::Upload,
            Self::Install,
            Self::Add,
            Self::Deploy,
            Self::Bridge,
            Self::Kill,
            Self::Erase,
        ]
    }

    fn to_possible_value(&self) -> Option<clap::builder::PossibleValue> {
        match self {
            Self::Admin => Some(clap::builder::PossibleValue::new("admin")),
            Self::Write => Some(clap::builder::PossibleValue::new("write")),
            Self::Upload => Some(clap::builder::PossibleValue::new("upload")),
            Self::Install => Some(clap::builder::PossibleValue::new("install")),
            Self::Add => Some(clap::builder::PossibleValue::new("add")),
            Self::Deploy => Some(clap::builder::PossibleValue::new("deploy")),
            Self::Bridge => Some(clap::builder::PossibleValue::new("bridge")),
            Self::Kill => Some(clap::builder::PossibleValue::new("kill")),
            Self::Erase => Some(clap::builder::PossibleValue::new("erase")),
        }
    }
}

#[derive(Subcommand)]
enum UserSubcommands {
    List,
    /// username can't collide with app names
    Create {
        username: String,
        password: String,
        /// has to start assigned to at least one group
        group: String,
    },
    Add {
        app: String,
        username: String,
    },
    Assign {
        app: String,
        username: String,
        permission: Permission,
    },
    Remove {
        app: String,
        username: String,
        permission: Permission,
    },
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();

    match &cli.command {
        // operations that are only run from command line
        Commands::Init {
            environment,
            port,
            password,
        } => {
            let qr_code = Admin::init(environment, port, password)?;
            println!("data:image/png;base64,{qr_code}")
        }
        Commands::Build { path } => {
            let path = Path::new(path);
            std::env::set_current_dir(path)?;
            let project_dir = std::env::current_dir()?;

            let config_str = std::fs::read_to_string("./ordinary.toml")?;
            let config: AppConfig = toml::from_str(&config_str).unwrap();

            if let Some(extensions) = config.extensions {
                for config in extensions {
                    let path = project_dir.join(config.dir_path);
                    std::env::set_current_dir(path)?;

                    std::process::Command::new("cargo")
                        .args(["build", "--target", "wasm32-wasip1", "--release"])
                        .output()?;

                    let extension_bytes =
                        std::fs::read("target/wasm32-wasip1/release/extension.wasm")?;

                    println!(
                        "extension '{}', lang: {:?}, size: {}",
                        config.name,
                        config.lang,
                        extension_bytes.len()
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

            let mut model_config_map = BTreeMap::new();

            if let Some(models) = config.models {
                for model_config in models {
                    model_config_map.insert(model_config.name.clone(), model_config.clone());
                }
            }

            let mut client_file = r#"/// generated
use askama::Template;
use wasm_bindgen::prelude::*;
"#
            .to_string();

            if let Some(templates) = config.templates {
                for template_config in templates {
                    let path = project_dir.join(&template_config.path);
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

                    let (server, client) = generate::template::generate_template_renderers(
                        file_name,
                        template_config.clone(),
                        &model_config_map,
                    );

                    client_file = format!("{}\n\n{}", client_file, client);

                    // server
                    std::fs::create_dir_all(
                        server_dir_path.join(&template_config.name).join("src"),
                    )?;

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

[dependencies.getrandom02] 
package = "getrandom"
version = "0.2.15"
features = ["js"]

[dependencies.getrandom03]
package = "getrandom"
version = "0.3.2"
features = ["wasm_js"]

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

            // RUSTFLAGS='--cfg getrandom_backend="wasm_js"' wasm-pack build --target web --release --out-dir ./wasm --out-name client
        }
        Commands::Standalone { path } => {
            let path = Path::new(path);
            std::env::set_current_dir(path)?;

            let config_str = std::fs::read_to_string("./ordinary.toml")?;

            let config: AppConfig = toml::from_str(&config_str).unwrap();
            let name = config.domain.clone();

            let app = Arc::new(App::new(config.clone())?);

            let app_clone = app.clone();

            if let Some(assets) = config.assets {
                let parent_path = Path::new(&assets.dir_path);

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

            // let client_js = std::fs::read("./.ordinary/gen/client/wasm/client.js")?;
            // let client_wasm = std::fs::read("./.ordinary/gen/client/wasm/client_bg.wasm")?;

            // app_clone.put_asset("wasm/client.js", &client_js)?;
            // app_clone.put_asset("wasm/client_bg.wasm", &client_wasm)?;

            if let Some(extensions) = config.extensions {
                for (i, config) in extensions.iter().enumerate() {
                    if i <= 255 {
                        let path = Path::new(&config.dir_path)
                            .join("target/wasm32-wasip1/release/extension.wasm");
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
        }
        Commands::Start { environment } => {
            let config_file = std::fs::read_to_string(format!(
                "./.ordinary/environments/{}/Config.toml",
                environment
            ))?;
            let config: EnvConfig = toml::from_str(&config_file)?;

            let admin = Admin::new(config)?;

            admin.start().await?;
        }

        // once admin server is running these hit it from the
        // remote. you should only need to ssh into the server
        // you want to run the server on, once. then everything
        // can be done from the remote machine.
        Commands::Login {
            domain,
            username,
            password,
            mfa_code,
        } => {
            AdminClient::login(domain, username, password, mfa_code).await?;
        }
        Commands::Logout { domain } => {}

        Commands::User { domain, command } => match command {
            UserSubcommands::List => {}
            UserSubcommands::Create {
                username,
                password,
                group,
            } => {}
            UserSubcommands::Add { username, app } => {}
            UserSubcommands::Assign {
                app,
                username,
                permission,
            } => {}
            UserSubcommands::Remove {
                app,
                username,
                permission,
            } => {}
        },

        Commands::Deploy { domain, app } => {
            println!("deploy app");
        }
        Commands::List { domain } => {}
        Commands::Bridge {
            domain,
            app,
            remote,
        } => {
            println!("bridge {app} to {remote}");
        }
        Commands::Kill { domain, app } => {
            println!("kill {app}");
        }
        Commands::Erase { domain, app } => {
            println!("erase {app}");
        }
        Commands::Add {
            domain,
            app,
            plugin,
        } => {}
        Commands::Install {
            domain,
            app,
            extension,
        } => {
            println!("install {extension} for {app}");
        }
        Commands::Upload {
            domain,
            app,
            template,
        } => {
            println!("upload {template} for {app}");
        }
        Commands::Write {
            domain,
            app,
            assets,
        } => {}
    };

    Ok(())
}

fn traverse(dir: &Path, cb: &dyn Fn(&DirEntry)) -> std::io::Result<()> {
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
