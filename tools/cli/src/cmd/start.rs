use godfather::Admin;

pub async fn start(environment: &String) -> Result<(), Box<dyn std::error::Error>> {
    let admin = Admin::new(environment)?;

    admin.start().await?;

    Ok(())
}
