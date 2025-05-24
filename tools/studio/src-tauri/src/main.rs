// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{
    fs::{create_dir_all, File},
    io::Write,
};

use godfather::Admin;
use tauri::async_runtime::TokioRuntime;

fn main() {
    std::thread::spawn(|| {
        match Admin::init("studio", "8080", "password") {
            Ok((_, secret)) => {
                if create_dir_all("./.ordinary/studio").is_ok() {
                    if let Ok(mut file) = File::create("./.ordinary/studio/mfa_secret") {
                        if let Err(err) = file.write_all(&secret) {
                            println!("{err}");
                        }
                    }
                };
            }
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
