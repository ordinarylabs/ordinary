// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use ordinary::Admin;
use tauri::async_runtime::TokioRuntime;

fn main() {
    std::thread::spawn(|| {
        match Admin::init("studio", "8080", "password") {
            Ok(_) => {}
            Err(err) => println!("{err}"),
        };

        if let Ok(admin) = Admin::new("studio") {
            if let Ok(rt) = TokioRuntime::new() {
                rt.block_on(async move {
                    if let Err(err) = admin.start().await {
                        println!("{err}");
                    }
                });
            }
        }
    });

    ordinary_studio_lib::run()
}
