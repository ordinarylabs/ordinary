use std::io::Write;

pub fn new(name: &String, domain: &String) -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir(name)?;

    let ordinary_toml = format!(r#"domain = "{}""#, domain);

    let mut file = std::fs::File::create(format!("{}/ordinary.toml", name))?;
    file.write_all(ordinary_toml.as_bytes())?;

    Ok(())
}
