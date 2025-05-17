use clap::{Parser, Subcommand};
use configinator::AppConfig;
use skyhook::App;

mod cmd;
mod generate;
mod utils;

#[derive(Parser)]
#[command(version, about, long_about = None)]
#[command(propagate_version = true)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// create a new project
    New {
        /// project name
        name: String,
        /// project domain
        domain: String,
    },
    /// build a project
    Build {
        /// project path
        project: String,
    },
    /// run a standalone app
    Run {
        /// project path
        project: String,
    },
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();

    match &cli.command {
        Commands::New { name, domain } => cmd::new(name, domain)?,
        Commands::Build { project } => cmd::build(project)?,
        Commands::Run { project } => cmd::run(project).await?,
    };

    Ok(())
}
