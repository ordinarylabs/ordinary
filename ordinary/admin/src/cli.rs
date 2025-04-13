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
    Init { config: String },
    Start { config: String },
    Deploy { config: String },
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

        Commands::Deploy { config } => {
            println!("deploy app with {config}");
        }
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
