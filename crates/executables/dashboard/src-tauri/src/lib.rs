use tauri::{WebviewUrl, WebviewWindowBuilder};

// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! You've been greeted from Rust!", name)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let win_builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
                .title("Ordinary Dashboard")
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
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![greet])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
