use clap::{Parser, Subcommand};
use ordinary::{Admin, AdminConfig};

#[derive(Parser)]
#[command(version, about, long_about = None)]
#[command(propagate_version = true)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    // configs should probably just start naked and then
    // exist for the project. there should only be one
    // admin process per physical device, so it should
    // probably just live in `~/.ordinary`
    //
    // also need to set up password recovery options, and
    // MFA recovery codes. you should also be able to change
    // your password and your username.
    Init {
        /// path where the project should be created
        project: String,
        /// admin password
        password: String,
    },
    Start {
        /// project path
        project: String,
    },

    Login {
        username: String,
        password: String,
    },

    // create, delete, list
    User {
        #[command(subcommand)]
        command: UserSubcommands,
    },
    // create, assign (user|app)
    Group {
        #[command(subcommand)]
        command: GroupSubcommands,
    },

    Deploy {
        config: String,
    },
    // list all running apps
    Ls,
    Bridge {
        app: String,
        remote: String,
    },
    Kill {
        app: String,
    },
    Install {
        plugin: String,
        app: String,
    },
    Upload {
        template: String,
        app: String,
    },
    Erase {
        app: String,
    },
}

#[derive(Subcommand)]
enum UserSubcommands {
    Ls,
    Create { username: String, password: String },
    Delete { username: String },
}

#[derive(Subcommand)]
enum GroupSubcommands {
    Ls,
    Create,
    Assign {
        group_uuid: String,
        /// entity_uuid is the app uuid or user uuid
        entity_uuid: String,
    },
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();

    match &cli.command {
        // operations that are only run from command line
        Commands::Init { project, password } => {
            let qr_code = Admin::init(project, password)?;
            println!("data:image/png;base64,{qr_code}")
        }
        Commands::Start { project } => {
            let config_file = std::fs::read_to_string(format!("./{}/admin.toml", project))?;
            let config: AdminConfig = toml::from_str(&config_file)?;

            let admin = Admin::new(config)?;

            admin.start().await?;
        }

        Commands::Login { username, password } => {}
        Commands::User { command } => match command {
            UserSubcommands::Ls => {}
            UserSubcommands::Create { username, password } => {}
            UserSubcommands::Delete { username } => {}
        },
        Commands::Group { command } => match command {
            GroupSubcommands::Ls => {}
            GroupSubcommands::Create => {}
            GroupSubcommands::Assign {
                group_uuid,
                entity_uuid,
            } => {}
        },

        Commands::Deploy { config } => {
            println!("deploy app with {config}");
        }
        Commands::Ls => {}
        // multi-instance bridge/sync facilitation
        Commands::Bridge { app, remote } => {
            println!("bridge {app} to {remote}");
        }
        Commands::Kill { app } => {
            println!("kill {app}");
        }
        Commands::Install { plugin, app } => {
            println!("install {plugin} for {app}");
        }
        Commands::Upload { template, app } => {
            println!("upload {template} for {app}");
        }
        Commands::Erase { app } => {
            println!("erase {app}");
        }
    };

    Ok(())
}
