//! File type detection by extension. No dependencies, because the context-menu DLL compiles this file too
//! (app/menu, via #[path]) to hide "Konvertieren…" for files ClickConvert does not know.

use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Image,
    Video,
    Audio,
    Zip,
    Other, // anything else: still zippable
}

/// File extension (lowercase) -> kind and the label shown in the header.
fn classify(ext: &str) -> Option<(Kind, &'static str)> {
    Some(match ext {
        "jpg" | "jpeg" => (Kind::Image, "JPG"),
        "png" => (Kind::Image, "PNG"),
        "webp" => (Kind::Image, "WebP"),
        "avif" => (Kind::Image, "AVIF"),
        "gif" => (Kind::Image, "GIF"),
        "tif" | "tiff" => (Kind::Image, "TIFF"),
        "bmp" => (Kind::Image, "BMP"),
        "ico" => (Kind::Image, "ICO"),
        "heic" | "heif" => (Kind::Image, "HEIC"),
        "mp4" => (Kind::Video, "MP4"),
        "mov" => (Kind::Video, "MOV"),
        "mkv" => (Kind::Video, "MKV"),
        "webm" => (Kind::Video, "WebM"),
        "avi" => (Kind::Video, "AVI"),
        "wmv" => (Kind::Video, "WMV"),
        "m4v" => (Kind::Video, "M4V"),
        "flv" => (Kind::Video, "FLV"),
        "mpg" | "mpeg" => (Kind::Video, "MPEG"),
        "3gp" => (Kind::Video, "3GP"),
        "mp3" => (Kind::Audio, "MP3"),
        "m4a" => (Kind::Audio, "M4A"),
        "wav" => (Kind::Audio, "WAV"),
        "flac" => (Kind::Audio, "FLAC"),
        "ogg" => (Kind::Audio, "OGG"),
        "opus" => (Kind::Audio, "Opus"),
        "aac" => (Kind::Audio, "AAC"),
        "aif" | "aiff" => (Kind::Audio, "AIFF"),
        "zip" => (Kind::Zip, "ZIP"),
        _ => return None,
    })
}

/// Kind and header label of a path; unknown types (and folders) are `Other`.
pub fn kind_of(path: &Path) -> (Kind, &'static str) {
    path.extension()
        .and_then(|e| e.to_str())
        .and_then(|e| classify(&e.to_ascii_lowercase()))
        .unwrap_or((Kind::Other, "Datei"))
}
