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
    Preview {
        /// project path
        project: String,
    },
    /// generate static files for a project
    ///
    /// note: must be run while the preview server is running
    Generate {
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
        Commands::Preview { project } => cmd::preview(project).await?,
        Commands::Generate { project } => cmd::generate(project).await?,
    };

    Ok(())
}
