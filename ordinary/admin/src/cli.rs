use std::{
    collections::BTreeMap,
    fs::{self, DirEntry, File},
    io::Write,
    path::Path,
    sync::Arc,
};

use clap::{Parser, Subcommand};
use heck::ToPascalCase;
use ordinary::{Admin, AdminClient, EnvConfig};
use skyhook::{App, AppConfig};
use stencilr::TemplateField;
use stewball::ModelFieldKind;
use tokio::net::TcpListener;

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

            let gen_dir_path = project_dir.join("gen");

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

            if let Some(templates) = config.templates {
                for template_config in templates {
                    let path = project_dir.join(template_config.path);
                    let template_str = std::fs::read_to_string(&path)?;

                    println!(
                        "template '{}', mime: {}, size: {}",
                        template_config.name,
                        template_config.mime,
                        template_str.len()
                    );

                    if let Some(fields) = template_config.fields {
                        for field in fields {
                            match field {
                                TemplateField::Model { name, fields } => {
                                    let prefix = format!(
                                        "{}Template{}",
                                        template_config.name.to_pascal_case(),
                                        name.to_pascal_case()
                                    );

                                    let mut sub_structs = vec![];

                                    let mut str_struct = format!("struct {} {{", &prefix);

                                    if let Some(model_config) = model_config_map.get(&name) {
                                        let mut model_field_map = BTreeMap::new();
                                        let mut model_link_map = BTreeMap::new();

                                        for model_field in model_config.fields.clone() {
                                            model_field_map.insert(
                                                model_field.name.clone(),
                                                model_field.clone(),
                                            );
                                        }

                                        if let Some(links) = model_config.links.clone() {
                                            for model_link in links.clone() {
                                                model_link_map.insert(
                                                    model_link.name.clone(),
                                                    model_link.clone(),
                                                );
                                            }
                                        }

                                        for template_field in fields {
                                            if let Some(model_field) =
                                                model_field_map.get(&template_field.name)
                                            {
                                                let (kind, sub_struct) =
                                                    model_field.kind.to_stringified_type(&prefix);

                                                if let Some((name, fields)) = sub_struct {
                                                    let mut sub_struct =
                                                        format!("struct {} {{", name);

                                                    // todo: add the guts and make this whole thing recursive

                                                    sub_struct = format!("{}\n}}", sub_struct);
                                                    sub_structs.push(sub_struct);
                                                }

                                                str_struct = format!(
                                                    "{}\n  {}: {},",
                                                    str_struct, template_field.name, kind
                                                );
                                            }

                                            if let Some(model_link) =
                                                model_link_map.get(&template_field.name)
                                            {
                                                if let Some(model_config) =
                                                    model_config_map.get(&model_link.model)
                                                {
                                                    let prefix = format!(
                                                        "{}{}",
                                                        prefix,
                                                        template_field.name.to_pascal_case()
                                                    );

                                                    str_struct = format!(
                                                        "{}\n  {}: {},",
                                                        str_struct, template_field.name, prefix,
                                                    );

                                                    for model_field in model_config.fields.clone() {
                                                        model_field_map.insert(
                                                            model_field.name.clone(),
                                                            model_field.clone(),
                                                        );
                                                    }

                                                    if let Some(template_fields) =
                                                        template_field.fields.clone()
                                                    {
                                                        for template_field in template_fields {
                                                            if let Some(model_field) =
                                                                model_field_map
                                                                    .get(&template_field.name)
                                                            {
                                                                let (kind, sub_struct) =
                                                                    model_field
                                                                        .kind
                                                                        .to_stringified_type(
                                                                            &prefix,
                                                                        );

                                                                if let Some((name, fields)) =
                                                                    sub_struct
                                                                {
                                                                    let mut sub_struct = format!(
                                                                        "struct {} {{",
                                                                        name
                                                                    );

                                                                    // todo: add the guts and make this whole thing recursive

                                                                    sub_struct = format!(
                                                                        "{}\n}}",
                                                                        sub_struct
                                                                    );
                                                                    sub_structs.push(sub_struct);
                                                                }

                                                                // str_struct = format!(
                                                                //     "{}\n  {}: {},",
                                                                //     str_struct,
                                                                //     template_field.name,
                                                                //     kind
                                                                // );
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }

                                    str_struct = format!("{}\n}}", str_struct);

                                    for sub_struct in sub_structs {
                                        str_struct = format!("{}\n\n{}", str_struct, sub_struct);
                                    }

                                    println!("{}", str_struct);
                                }
                            }
                        }
                    }

                    let file_name = match path.extension() {
                        Some(ext) => match ext.to_str() {
                            Some(ext) => format!("{}.{}", template_config.name, ext),
                            None => template_config.name,
                        },
                        None => template_config.name,
                    };

                    let file_path = templates_dir_path.join(&file_name);
                    let mut file = File::create(file_path)?;

                    file.write_all(template_str.as_bytes())?;
                }
            }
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

            if let Some(templates) = config.templates {
                for config in templates {}
            }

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
