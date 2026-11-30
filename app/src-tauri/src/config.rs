//! settings.json and presets.json in %LOCALAPPDATA%\ClickConvert (format: replica/config.schema.json).
//! Small files, read on every use. A broken file is kept as *.bak and replaced by defaults, never a crash.
//! Everything coming from the UI is validated here (trust boundary).

use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::path::{Path, PathBuf};

const MAX_RECENT: usize = 8;
const MAX_FAVORITES: usize = 12;
const MAX_PRESETS: usize = 200;

/// `%LOCALAPPDATA%\ClickConvert` (real path: the MSIX turns write virtualization off).
pub fn dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("ClickConvert")
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Params {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale_pct: Option<u16>,
}

impl Params {
    pub fn validate(&self) -> Result<(), String> {
        if self.quality.is_some_and(|q| !(1..=100).contains(&q)) {
            return Err("Qualität muss zwischen 1 und 100 liegen".into());
        }
        if self.scale_pct.is_some_and(|s| !(1..=400).contains(&s)) {
            return Err("Größe muss zwischen 1 und 400 % liegen".into());
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub version: u8,
    pub favorites: Vec<String>,
    pub recent: Vec<String>,
    /// Aurora drift on/off (WCAG 2.2.2: moving content needs a way to stop it).
    pub animations: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { version: 1, favorites: vec![], recent: vec![], animations: true }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Preset {
    pub id: String,
    pub name: String,
    pub target: String,
    #[serde(default)]
    pub params: Params,
    pub input_exts: Vec<String>,
    pub order: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
struct PresetFile {
    version: u8,
    presets: Vec<Preset>,
}

impl Default for PresetFile {
    fn default() -> Self {
        PresetFile { version: 1, presets: vec![] }
    }
}

fn load<T: DeserializeOwned + Default>(path: &Path) -> T {
    let Ok(bytes) = std::fs::read(path) else { return T::default() };
    serde_json::from_slice(&bytes).unwrap_or_else(|_| {
        let _ = std::fs::rename(path, path.with_extension("json.bak"));
        T::default()
    })
}

fn save<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    std::fs::create_dir_all(path.parent().unwrap_or(Path::new("."))).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

pub fn settings_in(dir: &Path) -> Settings {
    load(&dir.join("settings.json"))
}
fn save_settings_in(dir: &Path, s: &Settings) -> Result<(), String> {
    save(&dir.join("settings.json"), s)
}
pub fn presets_in(dir: &Path) -> Vec<Preset> {
    let mut p = load::<PresetFile>(&dir.join("presets.json")).presets;
    p.sort_by_key(|p| p.order);
    p
}
fn save_presets_in(dir: &Path, presets: Vec<Preset>) -> Result<(), String> {
    save(&dir.join("presets.json"), &PresetFile { version: 1, presets })
}

/// Front of the recent list, without duplicates, at most MAX_RECENT.
pub fn remember_in(dir: &Path, choice: &str) {
    let mut s = settings_in(dir);
    s.recent.retain(|r| r != choice);
    s.recent.insert(0, choice.to_string());
    s.recent.truncate(MAX_RECENT);
    let _ = save_settings_in(dir, &s);
}

fn new_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let h = format!("{:016x}{:08x}{:08x}", t as u64, std::process::id(), N.fetch_add(1, Ordering::Relaxed) as u32);
    format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

/// Checks a preset from the UI and stores it (new id, appended at the end).
pub fn add_preset_in(dir: &Path, name: &str, target: &str, params: Params, input_exts: &[String]) -> Result<Preset, String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 60 {
        return Err("Der Name braucht 1 bis 60 Zeichen".into());
    }
    if !crate::formats::is_target(target) {
        return Err(format!("Unbekanntes Ziel {target}"));
    }
    params.validate()?;
    let exts: Vec<String> = input_exts.iter().map(|e| e.trim().trim_start_matches('.').to_ascii_lowercase()).collect();
    if exts.is_empty() || exts.iter().any(|e| e.is_empty() || e.len() > 8 || !e.chars().all(|c| c.is_ascii_alphanumeric())) {
        return Err("Ungültige Dateiendungen".into());
    }
    let mut presets = presets_in(dir);
    if presets.len() >= MAX_PRESETS {
        return Err("Zu viele Presets".into());
    }
    let order = presets.iter().map(|p| p.order + 1).max().unwrap_or(0);
    let preset = Preset { id: new_id(), name: name.to_string(), target: target.to_string(), params, input_exts: exts, order };
    presets.push(preset.clone());
    save_presets_in(dir, presets)?;
    Ok(preset)
}

pub fn preset_in(dir: &Path, id: &str) -> Option<Preset> {
    presets_in(dir).into_iter().find(|p| p.id == id)
}

// ---- Tauri commands (the app's real directory) ----

#[tauri::command]
pub fn settings_get() -> Settings {
    settings_in(&dir())
}

/// Adds or removes a favourite. Returns the new list.
#[tauri::command]
pub fn favorite_toggle(choice: String) -> Result<Vec<String>, String> {
    if !(crate::formats::is_target(&choice) || choice.starts_with("preset:")) {
        return Err(format!("Unbekanntes Ziel {choice}"));
    }
    let d = dir();
    let mut s = settings_in(&d);
    if s.favorites.contains(&choice) {
        s.favorites.retain(|f| f != &choice);
    } else if s.favorites.len() < MAX_FAVORITES {
        s.favorites.push(choice);
    }
    save_settings_in(&d, &s)?;
    Ok(s.favorites)
}

#[tauri::command]
pub fn animations_set(on: bool) -> Result<(), String> {
    let d = dir();
    let s = Settings { animations: on, ..settings_in(&d) };
    save_settings_in(&d, &s)
}

#[tauri::command]
pub fn recent_clear() -> Result<(), String> {
    let d = dir();
    let s = Settings { recent: vec![], ..settings_in(&d) };
    save_settings_in(&d, &s)
}

#[tauri::command]
pub fn presets_list() -> Vec<Preset> {
    presets_in(&dir())
}

#[tauri::command]
pub fn preset_save(name: String, target: String, params: Params, input_exts: Vec<String>) -> Result<Preset, String> {
    add_preset_in(&dir(), &name, &target, params, &input_exts)
}

#[tauri::command]
pub fn preset_delete(id: String) -> Result<(), String> {
    let d = dir();
    let mut presets = presets_in(&d);
    presets.retain(|p| p.id != id);
    save_presets_in(&d, presets)?;
    let key = format!("preset:{id}");
    let s = settings_in(&d);
    let s = Settings {
        favorites: s.favorites.into_iter().filter(|f| f != &key).collect(),
        recent: s.recent.into_iter().filter(|r| r != &key).collect(),
        ..s
    };
    save_settings_in(&d, &s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cc-config-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn missing_or_broken_files_give_defaults_and_keep_a_backup() {
        let d = tmp("broken");
        assert_eq!(settings_in(&d), Settings::default());
        std::fs::write(d.join("settings.json"), b"{ not json").unwrap();
        assert_eq!(settings_in(&d), Settings::default());
        assert!(d.join("settings.json.bak").exists());
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn recent_is_unique_newest_first_and_capped() {
        let d = tmp("recent");
        for t in ["JPG", "PNG", "JPG", "WebP", "A1", "A2", "A3", "A4", "A5", "A6"] {
            remember_in(&d, t);
        }
        let r = settings_in(&d).recent;
        assert_eq!(r.len(), MAX_RECENT);
        assert_eq!(&r[..2], ["A6", "A5"]);
        assert_eq!(r.iter().filter(|x| *x == "JPG").count(), 1);
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn presets_are_validated_and_round_trip() {
        let d = tmp("presets");
        let p = add_preset_in(&d, "  Fotos fürs Mail ", "JPG", Params { quality: Some(80), scale_pct: Some(50) }, &[".PNG".into(), "jpg".into()]).unwrap();
        assert_eq!(p.name, "Fotos fürs Mail");
        assert_eq!(p.input_exts, ["png", "jpg"]);
        assert_eq!(p.id.len(), 36);
        assert_eq!(preset_in(&d, &p.id), Some(p));
        assert!(add_preset_in(&d, "", "JPG", Params::default(), &["png".into()]).is_err());
        assert!(add_preset_in(&d, "x", "EXE", Params::default(), &["png".into()]).is_err());
        assert!(add_preset_in(&d, "x", "JPG", Params { quality: Some(0), scale_pct: None }, &["png".into()]).is_err());
        assert!(add_preset_in(&d, "x", "JPG", Params::default(), &["p/g".into()]).is_err());
        std::fs::remove_dir_all(&d).ok();
    }
}
