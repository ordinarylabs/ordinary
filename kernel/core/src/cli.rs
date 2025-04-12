use clap::{Parser, Subcommand};
use ordinary::Kernel;

#[derive(Parser)]
#[command(version, about, long_about = None)]
#[command(propagate_version = true)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    Start { kernel_config: Option<String> },
    Spawn { app_config: Option<String> },
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();

    match &cli.command {
        Commands::Start { kernel_config } => {
            let kernel = Kernel::new(kernel_config.clone())?;
            kernel.start().await?;
        }
        Commands::Spawn { app_config } => {
            println!("test: sup");
        }
    };

    Ok(())
}
