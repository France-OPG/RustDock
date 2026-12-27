#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config;
mod dock;
mod icons;
mod layered;
mod platform;
mod render;
mod settings;
mod update;
mod util;

use std::path::PathBuf;

/// Écrit sur la sortie standard. En build release (sous-système fenêtre), rattache
/// d'abord la console du parent pour que `--help` / `--version` fonctionnent depuis
/// un terminal, et retombe sur WriteFile si la sortie est redirigée (pipe/fichier).
fn console_out(text: &str) {
    #[cfg(debug_assertions)]
    {
        print!("{text}");
    }
    #[cfg(not(debug_assertions))]
    unsafe {
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::Storage::FileSystem::WriteFile;
        use windows::Win32::System::Console::{
            AttachConsole, GetStdHandle, WriteConsoleW, ATTACH_PARENT_PROCESS, STD_OUTPUT_HANDLE,
        };
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        let handle: HANDLE = match GetStdHandle(STD_OUTPUT_HANDLE) {
            Ok(h) => h,
            Err(_) => return,
        };
        if handle.0.is_null() || handle.0 as isize == -1 {
            return;
        }
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut written = 0u32;
        if WriteConsoleW(handle, &wide, Some(&mut written), None).is_err() {
            let mut w = 0u32;
            let _ = WriteFile(handle, Some(text.as_bytes()), Some(&mut w), None);
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut data_dir: Option<PathBuf> = None;
    let mut open_settings = false;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--data-dir" if i + 1 < args.len() => {
                data_dir = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--settings" => {
                open_settings = true;
                i += 1;
            }
            // Argument interne ajouté par une mise à jour : attend la fin de l'ancien processus.
            "--after-update" if i + 1 < args.len() => {
                std::env::set_var("RUSTDOCK_AFTER_UPDATE_PID", &args[i + 1]);
                i += 2;
            }
            "--dump-icons" if i + 1 < args.len() => {
                icons::debug_dump(&args[i + 1]);
                return;
            }
            "--version" | "-V" => {
                console_out(&format!("RustDock {}\n", env!("CARGO_PKG_VERSION")));
                return;
            }
            "--help" | "-h" => {
                console_out(&format!(
                    "RustDock {} - dock Windows natif en Rust\n\n\
USAGE : rustdock.exe [OPTIONS]\n\
  --data-dir <chemin>   dossier de configuration (defaut : %APPDATA%\\RustDock)\n\
  --settings            ouvre les parametres au demarrage\n\
  -V, --version         affiche la version\n\
  -h, --help            affiche cette aide\n",
                    env!("CARGO_PKG_VERSION")
                ));
                return;
            }
            _ => i += 1,
        }
    }
    if let Some(d) = data_dir {
        std::env::set_var("RUSTDOCK_DATA_DIR", d);
    }
    let code = app::run(open_settings);
    std::process::exit(code);
}
