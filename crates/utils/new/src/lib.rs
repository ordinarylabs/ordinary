use std::error::Error;
use std::{io::Write, path::Path};

use configinator::{
    AppConfig, CallCachePolicy, Content, ContentDefinition, TemplateCache, TemplateConfig,
};
use heck::ToTitleCase;
use notatype::ContentObject;

pub fn project(path: &String, domain: &String) -> Result<(), Box<dyn Error>> {
    let path = Path::new(path).join(domain);

    tracing::info!("creating project at {:?}", path);
    std::fs::create_dir_all(&path)?;

    let app_config = AppConfig {
        domain: domain.clone(),
        version: "0.1.0".into(),
        contacts: vec![],

        port: None,
        redirect_port: None,
        logging: None,
        // todo: set this on last arm of path
        globals: None,

        // todo: all of these should be set with defaults
        assets: None,
        content: None,
        error: None,
        // todo /
        flags: None,

        templates: None,
        auth: None,
        actions: None,
        models: None,
        integrations: None,
    };

    let ordinary_json = serde_json::to_string_pretty(&app_config)?;

    let mut file = std::fs::File::create(path.join("ordinary.json"))?;
    file.write_all(ordinary_json.as_bytes())?;

    template(
        &path.to_str().unwrap().into(),
        &"index".into(),
        &"/".into(),
        &"text/html".into(),
        &"Static".into(),
    )?;

    Ok(())
}

pub fn template(
    path: &String,
    name: &String,
    route: &String,
    mime: &String,
    call_cache: &String,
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

        let call_cache = match call_cache.as_str() {
            "Never" => Some(CallCachePolicy::Never),
            "Static" => Some(CallCachePolicy::Static),
            "Derived" => Some(CallCachePolicy::Derived),
            _ => None,
        };

        let cache = Some(TemplateCache {
            call: call_cache,
            http: None,
        });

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
    <header><a href="/">{{{{ domain }}}}</a></header>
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

pub fn content_def(path: &String, name: &String) -> Result<(), Box<dyn Error>> {
    let proj_path = Path::new(path);
    let ordinary_json = std::fs::read_to_string(proj_path.join("ordinary.json"))?;

    let mut app_config: AppConfig = serde_json::from_str(&ordinary_json)?;

    let mut file_path = "./content.json".to_string();

    let mut content_defs = match app_config.content {
        Some(d) => {
            file_path = d.file_path;
            d.definitions
        }
        None => {
            let mut file = std::fs::File::create(proj_path.join("content.json"))?;
            file.write_all(b"[]")?;

            vec![]
        }
    };

    if content_defs.len() < 255 {
        let next_idx = content_defs.len();

        content_defs.push(ContentDefinition {
            idx: next_idx as u8,
            name: name.clone(),
            fields: vec![],
        });

        app_config.content = Some(Content {
            definitions: content_defs,
            file_path,
        });

        let ordinary_json = serde_json::to_string_pretty(&app_config)?;

        let mut file = std::fs::File::create(proj_path.join("ordinary.json"))?;
        file.write_all(ordinary_json.as_bytes())?;
    } else {
        tracing::error!("cannot support more than 255 content definitions for a single project.")
    }

    Ok(())
}

pub fn content_obj(path: &String, object_json: &String) -> Result<(), Box<dyn Error>> {
    let proj_path = Path::new(path);
    let ordinary_json = std::fs::read_to_string(proj_path.join("ordinary.json"))?;

    let app_config: AppConfig = serde_json::from_str(&ordinary_json)?;

    if let Some(content) = app_config.content {
        let content_json = std::fs::read_to_string(proj_path.join(&content.file_path))?;

        let mut content_objects: Vec<ContentObject> = serde_json::from_str(&content_json)?;

        let new_obj: ContentObject = serde_json::from_str(&object_json)?;

        // todo: do more to verify the structure of the object is compatible with its instance_of

        content_objects.push(new_obj);

        let new_objects = serde_json::to_string_pretty(&content_objects)?;

        let mut file = std::fs::File::create(proj_path.join(&content.file_path))?;
        file.write_all(new_objects.as_bytes())?;
    }

    Ok(())
}
