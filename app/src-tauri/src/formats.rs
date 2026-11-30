//! What a selection can become: favourites, recent and presets first, then one group per kind of target,
//! for the picker window. Compiled in; every target is exercised by jobs::tests::every_offered_target_converts.

use crate::config::{Preset, Settings};
pub use crate::kinds::{kind_of, Kind};
use serde::Serialize;
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    Image,
    Video,
    Audio,
    Document,
    Archive,
}

impl Group {
    pub fn label(self) -> &'static str {
        match self {
            Group::Image => "Bild",
            Group::Video => "Video",
            Group::Audio => "Audio",
            Group::Document => "Dokument",
            Group::Archive => "Werkzeuge",
        }
    }
}

const IMAGE: &[&str] = &["JPG", "PNG", "WebP", "AVIF", "GIF", "TIFF", "BMP", "ICO"];
const VIDEO: &[&str] = &["MP4", "MOV", "MKV", "WebM", "AVI", "WMV", "M4V", "FLV", "MPEG", "3GP"];
const AUDIO: &[&str] = &["MP3", "M4A", "WAV", "FLAC", "OGG", "Opus", "AAC", "AIFF"];
const STILLS: &[&str] = &["GIF", "JPG", "PNG", "WebP"]; // from a video: animated GIF or one frame
pub const ZIP: &str = "ZIP";
pub const EXTRACT: &str = "Extract";
/// Several images -> one PDF with a page per image (the "PDF" target makes one PDF per image).
pub const MERGE_PDF: &str = "MergePDF";
pub const PRESET_PREFIX: &str = "preset:";

fn favourites(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Image => &["JPG", "PNG", "PDF"],
        Kind::Video => &["MP4", "GIF", "MP3"],
        Kind::Audio => &["MP3", "WAV"],
        Kind::Zip | Kind::Other => &[],
    }
}

/// One-word hint under a tile, so people can pick without knowing the format.
fn hint(kind: Kind, target: &str) -> &'static str {
    match (kind, target) {
        (Kind::Video, "JPG" | "PNG" | "WebP") => "Standbild",
        (Kind::Video, "GIF") => "animiert",
        (Kind::Video, t) if AUDIO.contains(&t) => "nur Ton",
        (_, "JPG") => "klein",
        (_, "PNG" | "TIFF" | "FLAC" | "WAV" | "AIFF") => "verlustfrei",
        (_, "WebP" | "AVIF") => "sehr klein",
        (_, "ICO") => "Icon",
        (_, "PDF") => "je Bild eine",
        (_, MERGE_PDF) => "alle in einer",
        (_, "MP4") => "passt überall",
        (_, "MP3") => "passt überall",
        (_, ZIP) => "gepackt",
        (_, EXTRACT) => "entpacken",
        _ => "",
    }
}

/// Text on the tile: the format, or a word for the tools.
fn label(target: &str) -> &str {
    match target {
        MERGE_PDF => "PDF",
        EXTRACT => "Entpacken",
        t => t,
    }
}

fn ext_of(path: &str) -> String {
    Path::new(path).extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

/// Every target for one kind, grouped, without `skip` (the format all files already have).
fn targets(kind: Kind, skip: &str) -> Vec<(Group, &'static str)> {
    let mut out = Vec::new();
    let mut add = |g: Group, list: &[&'static str]| out.extend(list.iter().filter(|t| **t != skip).map(|t| (g, *t)));
    match kind {
        Kind::Image => {
            add(Group::Image, IMAGE);
            add(Group::Document, &["PDF"]);
        }
        Kind::Video => {
            add(Group::Video, VIDEO);
            add(Group::Audio, AUDIO);
            add(Group::Image, STILLS);
        }
        Kind::Audio => add(Group::Audio, AUDIO),
        Kind::Zip => add(Group::Archive, &[EXTRACT]),
        Kind::Other => {}
    }
    if kind != Kind::Zip {
        out.push((Group::Archive, ZIP));
    }
    out
}

/// Is this a target id `convert` may be asked for?
pub fn is_target(id: &str) -> bool {
    id == MERGE_PDF
        || [Kind::Image, Kind::Video, Kind::Audio, Kind::Zip, Kind::Other]
            .iter()
            .any(|k| targets(*k, "").iter().any(|(_, t)| *t == id))
}

/// Can a file of this kind become `target`? In a mixed selection the others are skipped.
pub fn accepts(kind: Kind, target: &str) -> bool {
    target == ZIP || (target == MERGE_PDF && kind == Kind::Image) || targets(kind, "").iter().any(|(_, t)| *t == target)
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Choice {
    /// Target id ("JPG", "ZIP", "MergePDF") or "preset:<id>".
    pub id: String,
    pub label: String,
    pub hint: String,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct ChoiceGroup {
    pub label: &'static str,
    pub items: Vec<Choice>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Choices {
    /// File name for one file, "12 Bilder" / "3 Dateien" for several.
    pub title: String,
    /// "WebP" or "PNG, JPG" (formats in the selection).
    pub meta: String,
    pub groups: Vec<ChoiceGroup>,
    /// Ids the user marked as favourite (the UI shows a dot and offers to remove it).
    pub favorites: Vec<String>,
    /// Aurora drift on/off (setting).
    pub animations: bool,
    /// Extensions in the selection (lowercase, unique): what a preset saved from here applies to.
    pub exts: Vec<String>,
}

fn plural(kind: Kind, n: usize) -> String {
    let noun = match kind {
        Kind::Image => "Bilder",
        Kind::Video => "Videos",
        Kind::Audio => "Audiodateien",
        Kind::Zip => "ZIP-Archive",
        Kind::Other => "Dateien",
    };
    format!("{n} {noun}")
}

fn preset_hint(p: &Preset) -> String {
    let mut parts = vec![p.target.clone()];
    if let Some(q) = p.params.quality {
        parts.push(format!("Q{q}"));
    }
    if let Some(s) = p.params.scale_pct {
        parts.push(format!("{s} %"));
    }
    parts.join(" · ")
}

/// What the picker offers for these files. Favourites (user's, else defaults), recent, presets whose input
/// types fit every file, then targets grouped by kind. Mixed kinds get the union; non-matching files are
/// skipped at convert time.
pub fn choices(paths: &[String], settings: &Settings, presets: &[Preset]) -> Choices {
    let kinds: Vec<_> = paths.iter().map(|p| kind_of(Path::new(p))).collect();
    let Some(&(kind, first)) = kinds.first() else {
        return Choices { title: String::new(), meta: String::new(), groups: vec![], favorites: vec![], animations: settings.animations, exts: vec![] };
    };
    let same_kind = kinds.iter().all(|(k, _)| *k == kind);
    let same_format = kinds.iter().all(|(_, l)| *l == first);
    let hint_kind = if same_kind { kind } else { Kind::Other };

    let title = match paths {
        [one] => Path::new(one).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        _ if same_kind => plural(kind, paths.len()),
        _ => plural(Kind::Other, paths.len()),
    };
    let mut labels: Vec<&str> = Vec::new();
    for (_, l) in &kinds {
        if !labels.contains(l) {
            labels.push(l);
        }
    }
    let meta = labels.iter().take(4).copied().collect::<Vec<_>>().join(", ");

    // Union of what each kind can become (a target only one kind accepts still shows up).
    let mut all: Vec<(Group, &'static str)> = Vec::new();
    let skip = if same_format { first } else { "" };
    for (k, _) in &kinds {
        for t in targets(*k, skip) {
            if !all.iter().any(|(_, x)| *x == t.1) {
                all.push(t);
            }
        }
    }
    if same_kind && kind == Kind::Image && paths.len() > 1 {
        all.push((Group::Archive, MERGE_PDF));
    }
    // ZIP last in the tools.
    if let Some(i) = all.iter().position(|(_, t)| *t == ZIP) {
        let z = all.remove(i);
        all.push(z);
    }

    let fitting: Vec<&Preset> =
        presets.iter().filter(|p| paths.iter().all(|f| p.input_exts.contains(&ext_of(f)))).collect();
    let item = |id: &str| -> Option<Choice> {
        if let Some(pid) = id.strip_prefix(PRESET_PREFIX) {
            let p = fitting.iter().find(|p| p.id == pid)?;
            return Some(Choice { id: id.to_string(), label: p.name.clone(), hint: preset_hint(p) });
        }
        let t = all.iter().find(|(_, t)| *t == id)?.1;
        Some(Choice { id: t.to_string(), label: label(t).to_string(), hint: hint(hint_kind, t).to_string() })
    };

    let mut groups = Vec::new();
    let user_favs: Vec<Choice> = settings.favorites.iter().filter_map(|f| item(f)).collect();
    if !user_favs.is_empty() {
        groups.push(ChoiceGroup { label: "Favoriten", items: user_favs });
    } else if same_kind {
        let defaults: Vec<Choice> = favourites(kind).iter().filter_map(|f| item(f)).collect();
        if !defaults.is_empty() {
            groups.push(ChoiceGroup { label: "Häufig", items: defaults });
        }
    }
    let recent: Vec<Choice> =
        settings.recent.iter().filter(|r| !settings.favorites.contains(r)).filter_map(|r| item(r)).take(4).collect();
    if !recent.is_empty() {
        groups.push(ChoiceGroup { label: "Zuletzt", items: recent });
    }
    if !fitting.is_empty() {
        let items = fitting.iter().filter_map(|p| item(&format!("{PRESET_PREFIX}{}", p.id))).collect();
        groups.push(ChoiceGroup { label: "Presets", items });
    }
    let mut order: Vec<Group> = Vec::new();
    for (g, _) in &all {
        if !order.contains(g) {
            order.push(*g);
        }
    }
    for g in order {
        let items = all.iter().filter(|(tg, _)| *tg == g).filter_map(|(_, t)| item(t)).collect();
        groups.push(ChoiceGroup { label: g.label(), items });
    }
    let mut exts: Vec<String> = Vec::new();
    for e in paths.iter().map(|p| ext_of(p)).filter(|e| !e.is_empty()) {
        if !exts.contains(&e) {
            exts.push(e);
        }
    }
    Choices { title, meta, groups, favorites: settings.favorites.clone(), animations: settings.animations, exts }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Params;

    fn p(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }
    fn c(paths: &[&str]) -> Choices {
        choices(&p(paths), &Settings::default(), &[])
    }
    fn ids(c: &Choices, group: &str) -> Vec<String> {
        c.groups.iter().find(|g| g.label == group).map(|g| g.items.iter().map(|i| i.id.clone()).collect()).unwrap_or_default()
    }
    fn labels(c: &Choices) -> Vec<&'static str> {
        c.groups.iter().map(|g| g.label).collect()
    }

    #[test]
    fn one_png_offers_favourites_images_pdf_and_zip() {
        let c = c(&["C:\\x\\holiday.PNG"]);
        assert_eq!(c.title, "holiday.PNG");
        assert_eq!(c.meta, "PNG");
        assert_eq!(labels(&c), ["Häufig", "Bild", "Dokument", "Werkzeuge"]);
        assert_eq!(ids(&c, "Häufig"), ["JPG", "PDF"], "PNG itself is never offered");
        assert_eq!(ids(&c, "Bild").len(), 7);
        assert_eq!(ids(&c, "Werkzeuge"), ["ZIP"]);
    }

    #[test]
    fn video_offers_video_audio_and_stills_with_hints() {
        let c = c(&["a.mov"]);
        assert_eq!(labels(&c), ["Häufig", "Video", "Audio", "Bild", "Werkzeuge"]);
        assert!(!ids(&c, "Video").contains(&"MOV".to_string()));
        let mp3 = c.groups.iter().find(|g| g.label == "Audio").unwrap().items.iter().find(|i| i.id == "MP3").unwrap();
        assert_eq!(mp3.hint, "nur Ton");
    }

    #[test]
    fn several_images_can_become_one_pdf() {
        let two = c(&["a.png", "b.jpg"]);
        assert_eq!(two.title, "2 Bilder");
        assert_eq!(two.meta, "PNG, JPG");
        assert_eq!(ids(&two, "Werkzeuge"), [MERGE_PDF, ZIP]);
        assert!(ids(&two, "Bild").contains(&"PNG".to_string()) && ids(&two, "Bild").contains(&"JPG".to_string()));
        assert!(!ids(&c(&["a.png"]), "Werkzeuge").contains(&MERGE_PDF.to_string()));
    }

    #[test]
    fn mixed_selection_offers_the_union_and_accepts_filters_per_file() {
        let c = c(&["a.png", "b.mp4"]);
        assert_eq!(c.title, "2 Dateien");
        assert!(ids(&c, "Bild").contains(&"PNG".to_string()), "image target");
        assert!(ids(&c, "Video").contains(&"MKV".to_string()), "video target");
        assert!(accepts(Kind::Video, "MKV") && !accepts(Kind::Image, "MKV"));
        assert!(accepts(Kind::Image, "JPG") && accepts(Kind::Video, "JPG"), "video -> still frame");
        assert!(accepts(Kind::Other, ZIP));
    }

    #[test]
    fn unknown_files_zip_and_zips_extract() {
        assert_eq!(ids(&c(&["report.docx"]), "Werkzeuge"), ["ZIP"]);
        assert_eq!(ids(&c(&["pack.zip"]), "Werkzeuge"), ["Extract"]);
        assert!(c(&[]).groups.is_empty());
    }

    #[test]
    fn user_favourites_recent_and_fitting_presets_come_first() {
        let s = Settings { favorites: p(&["WebP", "preset:abc"]), recent: p(&["WebP", "AVIF", "MKV"]), ..Settings::default() };
        let preset = |id: &str, exts: &[&str]| Preset {
            id: id.into(), name: format!("P {id}"), target: "JPG".into(),
            params: Params { quality: Some(80), scale_pct: Some(50) }, input_exts: p(exts), order: 0,
        };
        let presets = [preset("abc", &["png"]), preset("vid", &["mp4"])];
        let c = choices(&p(&["a.png"]), &s, &presets);
        assert_eq!(labels(&c)[..3], ["Favoriten", "Zuletzt", "Presets"]);
        assert_eq!(ids(&c, "Favoriten"), ["WebP", "preset:abc"]);
        assert_eq!(ids(&c, "Zuletzt"), ["AVIF"], "no duplicates of favourites, no targets PNG cannot reach");
        assert_eq!(ids(&c, "Presets"), ["preset:abc"], "only presets whose input types fit");
        let tile = &c.groups[2].items[0];
        assert_eq!((tile.label.as_str(), tile.hint.as_str()), ("P abc", "JPG · Q80 · 50 %"));
    }

    #[test]
    fn target_ids_are_known() {
        assert!(is_target("PDF") && is_target("ZIP") && is_target("Extract") && is_target("3GP") && is_target(MERGE_PDF));
        assert!(!is_target("EXE"));
    }
}
