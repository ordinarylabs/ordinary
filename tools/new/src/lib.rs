use std::io::Write;

pub fn new(path: &String, domain: &String) -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir(domain)?;

    let ordinary_json = format!(
        r#"{{
    "domain": "{}"
}}"#,
        domain
    );

    let mut file = std::fs::File::create(format!("{}/ordinary.json", path))?;
    file.write_all(ordinary_json.as_bytes())?;

    Ok(())
}
