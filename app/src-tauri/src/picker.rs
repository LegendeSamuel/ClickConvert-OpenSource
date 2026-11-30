//! The picker window: created hidden at startup (so it opens instantly), filled and shown at the cursor when
//! the context menu sends a selection, hidden again after a choice or on focus loss.

use crate::formats::{choices, Choices};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST};

pub const LABEL: &str = "picker";
const CURSOR_GAP: i32 = 8;

static SELECTION: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The paths the picker currently shows (what `convert` works on).
pub fn selection() -> Vec<String> {
    SELECTION.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(LABEL)
}

/// Work area (screen minus taskbar) of the monitor under `pt`, in physical pixels.
fn work_area(pt: (i32, i32)) -> Option<(i32, i32, i32, i32)> {
    // SAFETY: plain Win32 queries with a stack-allocated, size-initialised MONITORINFO.
    unsafe {
        let mon = MonitorFromPoint(POINT { x: pt.0, y: pt.1 }, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(mon, &mut info).as_bool().then(|| {
            let r = info.rcWork;
            (r.left, r.top, r.right, r.bottom)
        })
    }
}

/// Top-left corner for a `w`×`h` window next to the cursor, flipped left/up where it would leave the work area.
pub fn place(cursor: (i32, i32), (w, h): (i32, i32), (left, top, right, bottom): (i32, i32, i32, i32)) -> (i32, i32) {
    let x = if cursor.0 + CURSOR_GAP + w <= right { cursor.0 + CURSOR_GAP } else { cursor.0 - CURSOR_GAP - w };
    let y = if cursor.1 + CURSOR_GAP + h <= bottom { cursor.1 + CURSOR_GAP } else { cursor.1 - CURSOR_GAP - h };
    (x.clamp(left, (right - w).max(left)), y.clamp(top, (bottom - h).max(top)))
}

/// Fill the picker with these files and show it at the cursor.
pub fn open(app: &AppHandle, paths: Vec<String>, cursor: (i32, i32)) {
    let Some(win) = window(app) else { return };
    let dir = crate::config::dir();
    let c: Choices = choices(&paths, &crate::config::settings_in(&dir), &crate::config::presets_in(&dir));
    *SELECTION.lock().unwrap_or_else(|e| e.into_inner()) = paths;
    let _ = win.emit("picker://open", &c);
    let size = win.outer_size().map(|s| (s.width as i32, s.height as i32)).unwrap_or((400, 480));
    let area = work_area(cursor).unwrap_or((0, 0, i32::MAX, i32::MAX));
    let (x, y) = place(cursor, size, area);
    let _ = win.set_position(PhysicalPosition::new(x, y));
    let _ = win.show();
    let _ = win.set_focus();
}

/// Settings window (S09/S10), created on first use and reused afterwards.
pub fn show_settings(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("settings") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    // Never build a webview window on the main thread (tray menu handler, sync command): on Windows that
    // deadlocks the event loop -> white window, then "Application Hang". From another thread Tauri hands the
    // creation to the event loop instead.
    let app = app.clone();
    std::thread::spawn(move || {
        let built = tauri::WebviewWindowBuilder::new(&app, "settings", tauri::WebviewUrl::App("settings.html".into()))
            .title("ClickConvert – Einstellungen")
            .inner_size(560.0, 600.0)
            .min_inner_size(420.0, 400.0)
            .build();
        if let Err(e) = built {
            trace!("settings window: {e}");
        }
    });
}

#[tauri::command]
pub fn settings_open(app: AppHandle) {
    if let Some(w) = window(&app) {
        let _ = w.hide();
    }
    show_settings(&app);
}

#[tauri::command]
pub fn picker_hide(app: AppHandle) {
    if let Some(w) = window(&app) {
        let _ = w.hide();
    }
}

/// The UI reports its content height so the window hugs it (capped by the CSS max height).
#[tauri::command]
pub fn picker_fit(app: AppHandle, height: f64) {
    let Some(w) = window(&app) else { return };
    let scale = w.scale_factor().unwrap_or(1.0);
    let width = w.outer_size().map(|s| s.width).unwrap_or(400);
    let h = (height.clamp(120.0, 600.0) * scale).round() as u32;
    let _ = w.set_size(PhysicalSize::new(width, h));
}

#[cfg(test)]
mod tests {
    use super::place;

    const SCREEN: (i32, i32, i32, i32) = (0, 0, 1920, 1040);

    #[test]
    fn opens_below_right_of_the_cursor() {
        assert_eq!(place((100, 100), (400, 300), SCREEN), (108, 108));
    }

    #[test]
    fn flips_at_the_right_and_bottom_edge() {
        assert_eq!(place((1900, 1000), (400, 300), SCREEN), (1492, 692));
    }

    #[test]
    fn stays_on_a_secondary_monitor_left_of_the_primary() {
        assert_eq!(place((-50, 20), (400, 300), (-1920, 0, 0, 1080)), (-458, 28));
    }
}
