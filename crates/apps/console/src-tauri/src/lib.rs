use std::fs;
use std::fs::DirEntry;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use base64::{engine::general_purpose::STANDARD as b64, Engine};

use configinator::AppConfig;
use totp_rs::{Algorithm, Secret, TOTP};

#[tauri::command]
async fn check_for_installed_components() -> Result<Vec<String>, ()> {
    tracing::info!("checking host for installed components...");

    let mut list = Vec::new();

    if let Ok(output) = Command::new("cargo").args(["--version"]).output()
        && output.status.success()
    {
        list.push(format!(
            "cargo-{}",
            std::str::from_utf8(&output.stdout)
                .unwrap()
                .split(" ")
                .nth(1)
                .unwrap(),
        ));
    }

    if let Ok(output) = Command::new("wasm-bindgen").args(["--version"]).output()
        && output.status.success()
    {
        list.push(format!(
            "wasm-bindgen-{}",
            std::str::from_utf8(&output.stdout)
                .unwrap()
                .split(" ")
                .nth(1)
                .unwrap()
                .trim(),
        ));
    }

    if let Ok(output) = Command::new("wasm-opt").args(["--version"]).output()
        && output.status.success()
    {
        list.push(format!(
            "wasm-opt-{}",
            std::str::from_utf8(&output.stdout)
                .unwrap()
                .split(" ")
                .nth(2)
                .unwrap(),
        ));
    }

    if let Ok(output) = Command::new("ordinary").args(["--version"]).output() {
        let mut out = format!(
            "ordinary-{}",
            std::str::from_utf8(&output.stdout)
                .unwrap()
                .split(" ")
                .nth(1)
                .unwrap(),
        );
        out.pop();

        if output.status.success() {
            list.push(out);
        }
    }

    if let Ok(output) = Command::new("ordinaryd").args(["--version"]).output() {
        let mut out = format!(
            "ordinaryd-{}",
            std::str::from_utf8(&output.stdout)
                .unwrap()
                .split(" ")
                .nth(1)
                .unwrap(),
        );
        out.pop();

        if output.status.success() {
            list.push(out)
        }
    }

    if let Ok(output) = Command::new("pnpm").args(["--version"]).output()
        && output.status.success()
    {
        let mut out = format!("pnpm-{}", std::str::from_utf8(&output.stdout).unwrap(), );

        out.pop();
        list.push(out)
    }

    for item in &list {
        tracing::info!("lang '{}' components installed!", item);
    }

    Ok(list)
}

#[tauri::command]
async fn install_rust_toolchain() -> Result<(), ()> {
    tracing::info!("installing rust components...");

    match Command::new("curl")
        .args([
            "--proto",
            "'=https'",
            "--tlsv1.2",
            "-sSf",
            "https://sh.rustup.rs",
            "|",
            "sh",
            "-s",
            "--",
            "-y",
        ])
        .output()
    {
        Ok(_) => {
            match Command::new("rustup")
                .args(["target", "add", "wasm32-wasip1", "wasm32-unknown-unknown"])
                .output()
            {
                Ok(_) => {}
                Err(err) => {
                    tracing::error!("failed to add wasm targets: {}", err);
                }
            }
        }
        Err(err) => {
            tracing::error!("failed to install rust: {}", err);
        }
    };
    Ok(())
}

#[tauri::command]
async fn install_wasm_bindgen() -> Result<(), ()> {
    tracing::info!("installing wasm bindgen CLI...");

    match Command::new("cargo")
        .args(["install", "wasm-bindgen-cli"])
        .output()
    {
        Ok(_) => {
            tracing::info!("wasm bindgen CLI installed")
        }
        Err(err) => {
            tracing::error!(%err, "failed to install wasm bindgen CLI");
        }
    };
    Ok(())
}

#[tauri::command]
async fn install_wasm_opt() -> Result<(), ()> {
    tracing::info!("installing wasm opt CLI...");

    match Command::new("cargo").args(["install", "wasm-opt"]).output() {
        Ok(_) => {
            tracing::info!("wasm opt CLI installed")
        }
        Err(err) => {
            tracing::error!(%err, "failed to install wasm opt CLI");
        }
    };
    Ok(())
}

#[tauri::command]
async fn install_ordinary_cli() -> Result<(), ()> {
    tracing::info!("installing ordinary CLI...");

    match Command::new("cargo").args(["install", "ordinary"]).output() {
        Ok(_) => {
            tracing::info!("ordinary CLI installed")
        }
        Err(err) => {
            tracing::error!(%err, "failed to install ordinary CLI");
        }
    };
    Ok(())
}

#[tauri::command]
async fn install_ordinaryd() -> Result<(), ()> {
    tracing::info!("installing ordinaryd...");

    match Command::new("cargo")
        .args(["install", "ordinaryd"])
        .output()
    {
        Ok(_) => {
            tracing::info!("ordinaryd installed")
        }
        Err(err) => {
            tracing::error!(%err, "failed to install ordinaryd");
        }
    };
    Ok(())
}

#[tauri::command]
async fn install_js_toolchain() -> Result<(), ()> {
    tracing::info!("installing js components...");

    match Command::new("curl")
        .args([
            "--proto",
            "'=https'",
            "--tlsv1.2",
            "-sSf",
            "https://get.volta.sh",
            "|",
            "sh",
        ])
        .output()
    {
        Ok(_) => match Command::new("volta").args(["install", "node"]).output() {
            Ok(_) => match Command::new("volta").args(["install", "pnpm"]).output() {
                Ok(_) => {}
                Err(err) => {
                    tracing::error!("failed to install pnpm: {}", err);
                }
            },
            Err(err) => {
                tracing::error!("failed to install node: {}", err);
            }
        },
        Err(err) => {
            tracing::error!("failed to install volta: {}", err);
        }
    };

    Ok(())
}

#[tauri::command]
async fn build(proj_path: &str) -> Result<(), ()> {
    match Command::new("ordinary").args(["build", proj_path]).output() {
        Ok(_) => {
            tracing::info!("project built");
        }
        Err(err) => {
            tracing::error!(%err, "failed to build");
        }
    }

    Ok(())
}

#[tauri::command]
fn list_servers() -> Vec<String> {
    let mut domains = vec![];

    if let Ok(entries) = fs::read_dir("./.ordinary/clients") {
        for entry in entries.flatten() {
            if let Some(name) = entry.path().components().next_back() {
                domains.push(name.as_os_str().to_str().expect("to be string").to_string())
            }
        }
    }

    domains
}

#[tauri::command]
async fn login(domain_account_password_mfa_code: Option<(&str, &str, &str, &str)>) -> Result<(), ()> {
    if let Some((domain, account, password, mfa_code)) = domain_account_password_mfa_code {
        match Command::new("ordinary")
            .args([
                "--verbose",
                "login",
                domain,
                account,
                password,
                mfa_code,
            ])
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .output()
        {
            Ok(_) => {
                tracing::info!("logged in");
            }
            Err(err) => {
                tracing::error!(%err, "failed to login");
            }
        }
    } else if let Ok(secret) = fs::read("./.ordinary/environments/console/mfa_secret")
        && let Ok(secret_bytes) = Secret::Raw(secret).to_bytes()
        && let Ok(totp) = TOTP::new(
        Algorithm::SHA1,
        6,
        1,
        30,
        secret_bytes,
        Some("console".to_string()),
        "root".to_string(),
    )
        && let Ok(mfa_code) = totp.generate_current()
    {
        match Command::new("ordinary")
            .args([
                "--verbose",
                "--admin-domain",
                "console.ordinary.local",
                "login",
                "http://localhost:8080",
                "root",
                "password",
                &mfa_code,
            ])
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .output()
        {
            Ok(_) => {
                tracing::info!("logged in");
            }
            Err(err) => {
                tracing::error!(%err, "failed to login");
            }
        }
    }

    Ok(())
}

fn get_deployed(proj_path: &str) -> Result<u16, ()> {
    match Command::new("ordinary")
        .args([
            "--admin-domain",
            "console.ordinary.local",
            "deploy",
            "http://localhost:8080",
            proj_path,
            "--clean-port-to-stdio",
        ])
        .output()
    {
        Ok(port) => {
            let str_port = std::str::from_utf8(&port.stdout).unwrap();

            tracing::info!("deployed and running on port {}", str_port);

            match str_port.parse::<u16>() {
                Ok(port) => Ok(port),
                Err(err) => {
                    tracing::error!(%err, "failed to parse port to u16");
                    Err(())
                }
            }
        }
        Err(err) => {
            tracing::error!(%err, "failed to deploy");
            Err(())
        }
    }
}

// app, model, content, integrations, additions
#[tauri::command]
async fn deploy(proj_path: &str) -> Result<u16, ()> {
    get_deployed(proj_path)
}

fn get_patched(proj_path: &str) -> Result<u16, ()> {
    match Command::new("ordinary")
        .args([
            "--admin-domain",
            "console.ordinary.local",
            "patch",
            "http://localhost:8080",
            proj_path,
            "--clean-port-to-stdio",
        ])
        .output()
    {
        Ok(port) => {
            let str_port = std::str::from_utf8(&port.stdout).unwrap();

            tracing::info!("deployed and running on port {}", str_port);

            match str_port.parse::<u16>() {
                Ok(port) => Ok(port),
                Err(err) => {
                    tracing::error!(%err, "failed to parse port to u16");
                    Err(())
                }
            }
        }
        Err(err) => {
            tracing::error!(%err, "failed to patch");
            Err(())
        }
    }
}

#[tauri::command]
async fn patch(proj_path: &str) -> Result<u16, ()> {
    get_patched(proj_path)
}

#[tauri::command]
async fn kill(proj_path: &str) -> Result<(), ()> {
    match Command::new("ordinary")
        .args([
            "--verbose",
            "--admin-domain",
            "console.ordinary.local",
            "kill",
            "http://localhost:8080",
            proj_path,
        ])
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .output()
    {
        Ok(_) => {
            tracing::info!("killed");
            Ok(())
        }
        Err(err) => {
            tracing::error!(%err, "failed to kill");
            Err(())
        }
    }
}

#[tauri::command]
async fn accounts_list(proj_path: &str) -> Result<String, ()> {
    match Command::new("ordinary")
        .args([
            "--admin-domain",
            "console.ordinary.local",
            "list-accounts",
            "http://localhost:8080",
            proj_path,
            "--clean-json-to-stdio",
        ])
        .output()
    {
        Ok(res) => {
            let accounts_json = std::str::from_utf8(&res.stdout).unwrap();

            tracing::info!("accounts retrieved");
            Ok(accounts_json.to_string())
        }
        Err(err) => {
            tracing::error!(%err, "failed to get accounts");
            Err(())
        }
    }
}

#[tauri::command]
async fn items_list(proj_path: &str, model_idx: u8) -> Result<String, ()> {
    match Command::new("ordinary")
        .args([
            "--admin-domain",
            "console.ordinary.local",
            "list-items",
            "http://localhost:8080",
            proj_path,
            "--model",
            &model_idx.to_string(),
            "--clean-json-to-stdio",
        ])
        .output()
    {
        Ok(res) => {
            let items_json = std::str::from_utf8(&res.stdout).unwrap();

            tracing::info!("items retrieved");
            Ok(items_json.to_string())
        }
        Err(err) => {
            tracing::error!(%err, "failed to get items");
            Err(())
        }
    }
}

// asset, theme
#[tauri::command]
async fn write(proj_path: &str, asset_path: &str) -> Result<(), ()> {
    match Command::new("ordinary")
        .args([
            "--verbose",
            "--admin-domain",
            "console.ordinary.local",
            "write",
            "http://localhost:8080",
            proj_path,
            asset_path,
        ])
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .output()
    {
        Ok(_) => {
            tracing::info!("written");
            Ok(())
        }
        Err(err) => {
            tracing::error!(%err, "failed to write");
            Err(())
        }
    }
}

// asset, theme
#[tauri::command]
async fn write_all(proj_path: &str) -> Result<(), ()> {
    match Command::new("ordinary")
        .args([
            "--verbose",
            "--admin-domain",
            "console.ordinary.local",
            "write-all",
            "http://localhost:8080",
            proj_path,
        ])
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .output()
    {
        Ok(_) => {
            tracing::info!("written");
            Ok(())
        }
        Err(err) => {
            tracing::error!(%err, "failed to write");
            Err(())
        }
    }
}

// template
#[tauri::command]
async fn upload(proj_path: &str, template_name: &str) -> Result<(), ()> {
    match Command::new("ordinary")
        .args([
            "--verbose",
            "--admin-domain",
            "console.ordinary.local",
            "upload",
            "http://localhost:8080",
            proj_path,
            template_name,
        ])
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .output()
    {
        Ok(_) => {
            tracing::info!("uploaded");
            Ok(())
        }
        Err(err) => {
            tracing::error!(%err, "failed to upload");
            Err(())
        }
    }
}

// templates
#[tauri::command]
async fn upload_all(proj_path: &str) -> Result<(), ()> {
    match Command::new("ordinary")
        .args([
            "--verbose",
            "--admin-domain",
            "console.ordinary.local",
            "upload-all",
            "http://localhost:8080",
            proj_path,
        ])
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .output()
    {
        Ok(_) => {
            tracing::info!("uploaded");
            Ok(())
        }
        Err(err) => {
            tracing::error!(%err, "failed to upload");
            Err(())
        }
    }
}

// action
#[tauri::command]
async fn install(proj_path: &str, action_name: &str) -> Result<(), ()> {
    match Command::new("ordinary")
        .args([
            "--verbose",
            "--admin-domain",
            "console.ordinary.local",
            "install",
            "http://localhost:8080",
            proj_path,
            action_name,
        ])
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .output()
    {
        Ok(_) => {
            tracing::info!("installed");
            Ok(())
        }
        Err(err) => {
            tracing::error!(%err, "failed to install");
            Err(())
        }
    }
}

// action
#[tauri::command]
async fn install_all(proj_path: &str) -> Result<(), ()> {
    match Command::new("ordinary")
        .args([
            "--verbose",
            "--admin-domain",
            "console.ordinary.local",
            "install-all",
            "http://localhost:8080",
            proj_path,
        ])
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .output()
    {
        Ok(_) => {
            tracing::info!("installed");
            Ok(())
        }
        Err(err) => {
            tracing::error!(%err, "failed to install");
            Err(())
        }
    }
}

fn get_updated(proj_path: &str) -> Result<(), ()> {
    match Command::new("ordinary")
        .args([
            "--verbose",
            "--admin-domain",
            "console.ordinary.local",
            "update",
            "http://localhost:8080",
            proj_path,
        ])
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .output()
    {
        Ok(_) => {
            tracing::info!("updated");
            Ok(())
        }
        Err(err) => {
            tracing::error!(%err, "failed to update");
            Err(())
        }
    }
}

// content
#[tauri::command]
async fn update(proj_path: &str) -> Result<(), ()> {
    get_updated(proj_path)
}

#[tauri::command]
async fn get_logs(proj_path: &str, query: &str) -> Result<String, ()> {
    match Command::new("ordinary")
        .args([
            "--admin-domain",
            "console.ordinary.local",
            "logs",
            "http://localhost:8080",
            proj_path,
            "--query",
            query,
            "--format",
            "all",
            "--clean-json-to-stdio",
        ])
        .output()
    {
        Ok(res) => {
            let logs_json = std::str::from_utf8(&res.stdout).unwrap();

            tracing::info!("logs retrieved");
            Ok(logs_json.to_string())
        }
        Err(err) => {
            tracing::error!(%err, "failed to get logs");
            Err(())
        }
    }
}

// SSG
#[tauri::command]
async fn download(proj_path: &str, port: u16, destination: &str) -> Result<(), ()> {
    // todo: replace with Command::new("ordinary")
    match moar::download(
        proj_path,
        &format!("http://localhost:{port}"),
        destination,
    )
        .await
    {
        Ok(_) => tracing::info!("downloaded!"),
        Err(err) => tracing::error!("{err}"),
    }

    Ok(())
}

#[tauri::command]
async fn new_project(proj_path: &str, domain: &str) -> Result<u16, ()> {
    // todo: replace with Command::new("ordinary")
    match itsalive::create_project(&proj_path.to_string(), &domain.to_string()) {
        Ok(_) => tracing::info!("new project created!"),
        Err(err) => tracing::error!("{err}"),
    };

    get_deployed(proj_path)
}

#[tauri::command]
async fn new_template(
    proj_path: &str,
    name: &str,
    route: &str,
    mime: &str,
    call_cache: &str,
) -> Result<u16, ()> {
    // todo: replace with Command::new("ordinary")
    match itsalive::add_template(
        &proj_path.to_string(),
        &name.to_string(),
        &route.to_string(),
        &mime.to_string(),
        &call_cache.to_string(),
    ) {
        Ok(_) => tracing::info!("new template created!"),
        Err(err) => tracing::error!("{err}"),
    };

    get_patched(proj_path)
}

#[tauri::command]
async fn new_content_def(proj_path: &str, name: &str) -> Result<u16, ()> {
    // todo: replace with Command::new("ordinary")
    match itsalive::add_content_def(&proj_path.to_string(), &name.to_string()) {
        Ok(_) => tracing::info!("new content definition!"),
        Err(err) => tracing::error!("{err}"),
    };

    get_patched(proj_path)
}

#[tauri::command]
async fn new_content_obj(proj_path: &str, object_json: &str) -> Result<(), ()> {
    // todo: replace with Command::new("ordinary")
    match itsalive::add_content_obj(&proj_path.to_string(), &object_json.to_string()) {
        Ok(_) => tracing::info!("new content definition!"),
        Err(err) => tracing::error!("{err}"),
    };

    get_updated(proj_path)
}

#[tauri::command]
fn get_config(path: &str) -> String {
    let path = Path::new(path).join("ordinary.json");
    if let Ok(ordinary_json) = fs::read_to_string(path) {
        match serde_json::from_str::<AppConfig>(&ordinary_json) {
            Ok(config) => {
                if let Ok(config_json) = serde_json::to_string(&config) {
                    return config_json;
                }
            }
            Err(err) => tracing::error!("err: {}", err.to_string()),
        }
    }

    String::new()
}

#[tauri::command]
fn get_assets_paths(proj_path: &str, assets_dir_path: &str) -> String {
    let full_path = Path::new(proj_path).join(assets_dir_path);

    let paths = Arc::new(Mutex::new(vec![]));

    match traverse(&full_path, &|entry| {
        let path = entry.path();
        if let Some(path) = path.to_str() {
            let paths = Arc::clone(&paths);
            let mut paths = paths.lock().unwrap();
            paths.push(path.to_string());
        }
    }) {
        Ok(_) => {
            let paths = Arc::clone(&paths);
            let paths = paths.lock().unwrap();

            serde_json::to_string(&paths.clone()).unwrap_or_default()
        }
        Err(_) => String::new(),
    }
}

#[tauri::command]
fn get_file_as_string(proj_path: &str, file_path: &str) -> String {
    let full_path = Path::new(proj_path).join(file_path);
    if let Ok(file) = fs::read_to_string(full_path) {
        return file;
    }

    String::new()
}

#[tauri::command]
fn write_string_to_file(proj_path: &str, file_path: &str, value: &str) {
    let full_path = Path::new(proj_path).join(file_path);
    if let Err(err) = fs::write(full_path, value) {
        tracing::error!("{err}");
    }
}

#[tauri::command]
fn get_file_as_b64(proj_path: &str, file_path: &str) -> String {
    let full_path = Path::new(proj_path).join(file_path);
    if let Ok(file) = fs::read(full_path) {
        return b64.encode(file);
    }

    String::new()
}

use tauri::{WebviewUrl, WebviewWindowBuilder};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let win_builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
                .title("")
                .inner_size(1600.0, 1000.0);

            #[cfg(target_os = "macos")]
            let win_builder = {
                use tauri::{PhysicalPosition, Position, TitleBarStyle};

                win_builder
                    .title_bar_style(TitleBarStyle::Overlay)
                    .traffic_light_position(Position::Physical(PhysicalPosition::new(25, 35)))
            };

            win_builder.build().unwrap();

            Ok(())
        })
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            new_project,
            new_template,
            new_content_def,
            new_content_obj,
            check_for_installed_components,
            install_rust_toolchain,
            install_wasm_bindgen,
            install_wasm_opt,
            install_ordinary_cli,
            install_ordinaryd,
            install_js_toolchain,
            build,
            list_servers,
            login,
            deploy,
            patch,
            kill,
            accounts_list,
            items_list,
            write,
            write_all,
            upload,
            upload_all,
            install,
            install_all,
            update,
            get_logs,
            download,
            get_config,
            get_assets_paths,
            get_file_as_string,
            write_string_to_file,
            get_file_as_b64,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

pub fn traverse(dir: &Path, cb: &dyn Fn(&DirEntry)) -> std::io::Result<()> {
    if dir.is_dir() {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                traverse(&path, cb)?;
            } else {
                cb(&entry);
            }
        }
    }
    Ok(())
}
