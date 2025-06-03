use std::io::Write;

pub fn new(path: &String, domain: &String) -> Result<(), Box<dyn std::error::Error>> {
    println!("creating project at {path}");
    std::fs::create_dir(path)?;

    let ordinary_json = format!(
        r#"{{
    "domain": "{}",
    "version": "0.1.0"
}}"#,
        domain
    );

    let mut file = std::fs::File::create(format!("{}/ordinary.json", path))?;
    file.write_all(ordinary_json.as_bytes())?;

    Ok(())
}
