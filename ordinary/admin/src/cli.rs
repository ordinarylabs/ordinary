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
    // ?? `init` command needs to accept a password
    // ?? to register the root user. the root user
    // ?? then has access to assign other users to groups
    //
    // !! group assignment needs to come with a permissions
    // !! check. only those with write access to the group
    // !! can add you to it. an object or an app should only
    // !! be able to be added to a group if you already have
    // !! permissions to read/write it.
    //
    // ** the "assign" operation needs the guardrails.
    // ** register needs to also check for if a user
    // ** already exists.
    //
    // also need to set up password recovery options, and
    // MFA recovery codes. you should also be able to change
    // your password and your username.
    Init { config: String },
    Start { config: String },

    Login,

    // create, delete, list
    User,
    // create, assign (user|app)
    Group,

    Deploy { config: String },
    // list all running apps
    Ls,
    Bridge { app: String, remote: String },
    Kill { app: String },
    Install { plugin: String, app: String },
    Upload { template: String, app: String },
    Erase { app: String },
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();

    match &cli.command {
        // operations that are only run from command line
        Commands::Init { config } => {
            println!("init instance with {config}");
        }
        Commands::Start { config } => {
            let config = std::fs::read_to_string(config)?;
            let config: AdminConfig = toml::from_str(&config)?;

            let admin = Admin::new(config)?;

            admin.start().await?;
        }

        Commands::Login => {}
        Commands::User => {}
        Commands::Group => {}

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
