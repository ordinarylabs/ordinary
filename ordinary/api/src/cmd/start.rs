use ordinary::{Admin, DeploymentEnvConfig};

pub async fn start(environment: &String) -> Result<(), Box<dyn std::error::Error>> {
    let config_file = std::fs::read_to_string(format!(
        "./.ordinary/environments/{}/Config.toml",
        environment
    ))?;
    let config: DeploymentEnvConfig = toml::from_str(&config_file)?;

    let admin = Admin::new(config)?;

    admin.start().await?;

    Ok(())
}
