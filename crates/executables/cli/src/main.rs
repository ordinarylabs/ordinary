#![warn(clippy::all, clippy::pedantic)]
#![allow(clippy::missing_errors_doc)]

use clap::Parser;
use ordinary::{run, setup};

#[allow(clippy::too_many_lines)]
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = ordinary::Cli::parse();

    setup(&cli)?;
    run(&cli).await
}
