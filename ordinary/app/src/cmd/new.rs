use std::io::Write;

// todo: evaluate https://crates.io/crates/dialoguer

pub fn new(name: &String, domain: &String) -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir(name)?;

    let ordinary_json = format!(
        r#"{{
    "domain": "{}"
}}"#,
        domain
    );

    let mut file = std::fs::File::create(format!("{}/ordinary.json", name))?;
    file.write_all(ordinary_json.as_bytes())?;

    Ok(())
}
