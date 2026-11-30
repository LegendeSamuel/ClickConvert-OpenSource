#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

/// Trace line in dev builds only (shows in the `tauri dev` console).
macro_rules! trace {
    ($($t:tt)*) => { if cfg!(debug_assertions) { eprintln!("[rc] {}", format!($($t)*)); } };
}

mod archive;
mod config;
mod formats;
mod kinds;
mod ipc;
mod jobs;
mod pdf;
mod picker;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;

/// Two instances would mean two pipe servers. A named mutex lives as long as the process; if it already
/// exists, another ClickConvert is running (the menu DLL starts us when the pipe is missing, so a race is possible).
fn already_running() -> bool {
    use windows::core::w;
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;
    // SAFETY: named mutex creation; the handle is intentionally kept open until the process exits.
    unsafe { CreateMutexW(None, false, w!("Local\\ClickConvert.SingleInstance")).is_ok() && GetLastError() == ERROR_ALREADY_EXISTS }
}

fn main() {
    if already_running() {
        trace!("already running");
        return;
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let settings = MenuItem::with_id(app, "settings", "Einstellungen…", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "ClickConvert beenden", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&settings, &quit])?;
            let mut tray = TrayIconBuilder::with_id("main")
                .tooltip("ClickConvert: Rechtsklick auf eine Datei → Konvertieren…")
                .menu(&menu)
                .on_menu_event(|app, e| match e.id().as_ref() {
                    "settings" => picker::show_settings(app),
                    "quit" => app.exit(0),
                    _ => {}
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;
            ipc::start(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            jobs::convert,
            jobs::job_cancel,
            jobs::log_open,
            jobs::reveal,
            picker::picker_hide,
            picker::picker_fit,
            picker::settings_open,
            config::settings_get,
            config::favorite_toggle,
            config::animations_set,
            config::recent_clear,
            config::presets_list,
            config::preset_save,
            config::preset_delete
        ])
        .run(tauri::generate_context!())
        .expect("ClickConvert failed to start");
}
