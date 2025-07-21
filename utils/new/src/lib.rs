use std::error::Error;
use std::{io::Write, path::Path};

use configinator::{AppConfig, TemplateCachePolicy, TemplateConfig};
use heck::ToTitleCase;

pub fn project(path: &String, domain: &String) -> Result<(), Box<dyn Error>> {
    tracing::info!("creating project at {path}");
    std::fs::create_dir_all(path)?;

    let app_config = AppConfig {
        domain: domain.clone(),
        version: "0.1.0".into(),

        port: None,
        // todo: set this on last arm of path
        globals: None,

        // todo: all of these should be set with defaults
        assets: None,
        templates: None,
        content: None,
        error: None,
        // todo /
        flags: None,

        auth: None,
        actions: None,
        models: None,
        integrations: None,
    };

    let ordinary_json = serde_json::to_string_pretty(&app_config)?;

    let mut file = std::fs::File::create(format!("{}/ordinary.json", path))?;
    file.write_all(ordinary_json.as_bytes())?;

    Ok(())
}

pub fn template(
    path: &String,
    name: &String,
    route: &String,
    mime: &String,
    cache: &String,
) -> Result<(), Box<dyn Error>> {
    let proj_path = Path::new(path);
    let ordinary_json = std::fs::read_to_string(proj_path.join("ordinary.json"))?;

    let mut app_config: AppConfig = serde_json::from_str(&ordinary_json)?;

    let mut templates = match app_config.templates {
        Some(t) => t,
        None => vec![],
    };

    if templates.len() < 255 {
        let next_idx = templates.len();

        let cache = match cache.as_str() {
            "Never" => Some(TemplateCachePolicy::Never),
            "Static" => Some(TemplateCachePolicy::Static),
            "Computed" => Some(TemplateCachePolicy::Computed),
            _ => None,
        };

        let file_ext = match mime.as_str() {
            "text/html" => "html",
            "text/xml" => "xml",
            "text/plain" => "txt",
            _ => "",
        };

        std::fs::create_dir_all(proj_path.join("templates"))?;

        let file_path = format!("./templates/{}.{}", name, file_ext);

        let mut file = std::fs::File::create(proj_path.join(&file_path))?;
        // todo: have a default file for each extension/mime type

        match mime.as_str() {
            "text/html" => {
                let default_html = format!(
                    r#"<!DOCTYPE html>
<html lang="en">

<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
</head>

<body>
    <h1>{}</h1>
</body>
"#,
                    name.to_title_case()
                );
                file.write_all(default_html.as_bytes())?;
            }
            _ => {
                file.write_all(&[][..])?;
            }
        }

        templates.push(TemplateConfig {
            idx: next_idx as u8,
            name: name.clone(),
            // todo: verify that route begins with "/" and is valid HTTP route
            route: route.clone(),
            // todo: check against valid mime types
            mime: mime.clone(),
            cache: cache,
            path: Some(file_path),
            protected: None,
            globals: None,
            flags: None,
            fields: None,
            params: None,
            content: None,
            models: None,
            actions: None,
            minify: None,
        });

        app_config.templates = Some(templates);

        let ordinary_json = serde_json::to_string_pretty(&app_config)?;

        let mut file = std::fs::File::create(proj_path.join("ordinary.json"))?;
        file.write_all(ordinary_json.as_bytes())?;
    } else {
        tracing::error!("cannot support more than 255 templates for a single project.")
    }

    Ok(())
}
