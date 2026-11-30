//! Conversion jobs, sequential. Every result is written to a temp name next to the source and renamed
//! into place only on success, so there is never a half-written file. The original is never touched.

use crate::archive;
use crate::config::{self, Params};
use crate::formats::{accepts, is_target, kind_of, Kind, EXTRACT, MERGE_PDF, PRESET_PREFIX, ZIP};
use crate::pdf;
use serde::Serialize;
use std::ffi::OsString;
use std::io::{BufRead, BufReader};
use std::iter::once;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
static QUEUE: Mutex<()> = Mutex::new(());
/// Set by the Cancel button; checked between files and by the ffmpeg watchdog.
/// shortcut: one flag for the one running job, a per-job token once jobs can run in parallel.
static CANCEL: AtomicBool = AtomicBool::new(false);
/// ffmpeg prints progress about twice a second; this long without any output means it hangs.
const STALL: Duration = Duration::from_secs(60);
pub const CANCELLED: &str = "abgebrochen";

/// Transparent pixels -> white before JPEG (which has no alpha); a no-op for opaque images.
const FLATTEN: &str = "split[bg][fg];[bg]drawbox=c=white:replace=1:t=fill[w];[w][fg]overlay=format=auto";

#[derive(Serialize, Clone)]
struct Start {
    rows: Vec<String>,
}
#[derive(Serialize, Clone)]
struct Row {
    index: usize,
    /// running | done | skipped | failed | cancelled
    state: &'static str,
    p: f64,
    message: Option<String>,
}
#[derive(Serialize, Clone)]
struct Done {
    outputs: Vec<String>,
    failed: usize,
    cancelled: usize,
}

fn emit<T: Serialize + Clone>(app: &AppHandle, event: &str, payload: T) {
    let _ = app.emit_to(crate::picker::LABEL, event, payload);
}

/// A picker choice turned into what to run: a preset brings its own target and options.
fn resolve(choice: &str, params: Option<Params>) -> Result<(String, Params), String> {
    if let Some(id) = choice.strip_prefix(PRESET_PREFIX) {
        let p = config::preset_in(&config::dir(), id).ok_or("Dieses Preset gibt es nicht mehr")?;
        return Ok((p.target, p.params));
    }
    if !is_target(choice) {
        return Err(format!("Unbekanntes Ziel {choice}"));
    }
    let params = params.unwrap_or_default();
    params.validate()?;
    Ok((choice.to_string(), params))
}

/// Converts the picker's current selection (crate::picker keeps it; the UI sends the choice and options).
/// One row per file (ZIP / one PDF: one row); a failing file never stops the others; files the target does
/// not fit (mixed selection) are skipped.
#[tauri::command]
pub fn convert(app: AppHandle, choice: String, params: Option<Params>) -> Result<(), String> {
    let paths = crate::picker::selection();
    if paths.is_empty() {
        return Err("Keine Dateien ausgewählt".into());
    }
    let (target, params) = resolve(&choice, params)?;
    config::remember_in(&config::dir(), &choice);
    std::thread::spawn(move || {
        // ponytail: one global queue lock; a real job list only if parallel jobs ever matter.
        let _turn = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
        CANCEL.store(false, Ordering::SeqCst);
        let paths: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
        let together = target == ZIP || target == MERGE_PDF;
        let rows: Vec<String> = match target.as_str() {
            ZIP => vec![format!("ZIP aus {} Dateien", paths.len())],
            MERGE_PDF => vec![format!("PDF aus {} Bildern", paths.len())],
            _ => paths.iter().map(|p| name_of(p)).collect(),
        };
        emit(&app, "job://start", Start { rows: rows.clone() });

        let (mut outputs, mut failed, mut cancelled) = (Vec::new(), 0, 0);
        for (index, name) in rows.iter().enumerate() {
            let row = |state, p, message| emit(&app, "job://row", Row { index, state, p, message });
            if CANCEL.load(Ordering::SeqCst) {
                cancelled += 1;
                row("cancelled", 0.0, None);
                continue;
            }
            if !together && !accepts(kind_of(&paths[index]).0, &target) {
                row("skipped", 1.0, Some(format!("passt nicht zu {target}")));
                continue;
            }
            row("running", 0.0, None);
            let report = |p: f64| emit(&app, "job://row", Row { index, state: "running", p, message: None });
            let result = match target.as_str() {
                ZIP => zip_job(&paths).map(Some),
                MERGE_PDF => merge_pdf_job(&paths, params, report).map(Some),
                _ => run_one(&paths[index], &target, params, report),
            };
            match result {
                Ok(Some(out)) => {
                    row("done", 1.0, None);
                    outputs.push(out);
                }
                Ok(None) => row("skipped", 1.0, Some(format!("ist schon {target}"))),
                Err(_) if CANCEL.load(Ordering::SeqCst) => {
                    cancelled += 1;
                    row("cancelled", 0.0, None);
                }
                Err(e) => {
                    failed += 1;
                    log_failure(name, &target, &e);
                    row("failed", 0.0, Some(e));
                }
            }
        }
        if !outputs.is_empty() {
            notify_done(&app, &outputs);
        }
        let outputs = outputs.iter().map(|o| o.to_string_lossy().into_owned()).collect();
        emit(&app, "job://done", Done { outputs, failed, cancelled });
    });
    Ok(())
}

#[tauri::command]
pub fn job_cancel() {
    CANCEL.store(true, Ordering::SeqCst);
}

/// `%LOCALAPPDATA%\ClickConvert\logs` (real, not virtualized: the manifest turns write virtualization off).
fn log_dir() -> PathBuf {
    config::dir().join("logs")
}

/// Appends one failure to clickconvert.log. Logging must never break a job, so errors are ignored.
fn log_failure(file: &str, target: &str, error: &str) {
    use std::io::Write;
    let dir = log_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("clickconvert.log")) {
        let _ = writeln!(f, "[{}] {file} -> {target}: {error}", now());
    }
}

/// Local time as `2026-11-20 14:05:09`.
fn now() -> String {
    // SAFETY: GetLocalTime only fills the returned struct.
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

#[tauri::command]
pub fn log_open() -> Result<(), String> {
    let dir = log_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Command::new("explorer.exe").arg(&dir).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Opens Explorer with the result selected. Only existing absolute paths (the UI is not trusted).
#[tauri::command]
pub fn reveal(path: String) -> Result<(), String> {
    let p = Path::new(&path);
    if !p.is_absolute() || !p.exists() {
        return Err("Datei nicht gefunden".into());
    }
    Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", p.display())).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// One file: extract a ZIP or convert. `Ok(None)` = already in the target format.
fn run_one(path: &Path, target: &str, params: Params, report: impl FnMut(f64)) -> Result<Option<PathBuf>, String> {
    if target == EXTRACT {
        extract_job(path).map(Some)
    } else {
        convert_one(path, target, params, report)
    }
}

/// Every image -> JPEG (with the options) -> one page each, in selection order. Saved next to the first
/// image, named after the folder.
fn merge_pdf_job(paths: &[PathBuf], params: Params, mut report: impl FnMut(f64)) -> Result<PathBuf, String> {
    let first = paths.first().ok_or("keine Bilder")?;
    let dir = parent_of(first);
    let stem = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Bilder".into());
    save_atomically(dir, &stem, Some("pdf"), |tmp| {
        let mut pages = Vec::with_capacity(paths.len());
        for (i, img) in paths.iter().enumerate() {
            let jpg = tmp.with_extension(format!("page{i}.jpg"));
            let n = paths.len() as f64;
            let made = run_ffmpeg(img, &jpg, &with_params(encode_args(Kind::Image, "jpg"), Kind::Image, "jpg", params), &mut |p| report((i as f64 + p) / n))
                .and_then(|()| std::fs::read(&jpg).map_err(|e| e.to_string()));
            let _ = std::fs::remove_file(&jpg);
            pages.push(made.map_err(|e| format!("{}: {e}", name_of(img)))?);
        }
        let refs: Vec<&[u8]> = pages.iter().map(Vec::as_slice).collect();
        std::fs::write(tmp, pdf::jpegs_to_pdf(&refs)?).map_err(|e| e.to_string())
    })
}

/// 1..=100 (worst..best) onto an encoder scale running from `best` to `worst`.
fn scale_quality(q: u8, best: u32, worst: u32) -> String {
    let q = u32::from(q.clamp(1, 100));
    if worst >= best {
        (worst - (q - 1) * (worst - best) / 99).to_string()
    } else {
        (worst + (q - 1) * (best - worst) / 99).to_string()
    }
}

/// Applies the picker options to encoder arguments: a scale filter in front of any existing -vf, and the
/// quality mapped onto the encoder's own knob (only where the base arguments already set one).
fn with_params(mut args: Vec<String>, src: Kind, target: &str, params: Params) -> Vec<String> {
    let t = target.to_ascii_lowercase();
    if let Some(s) = params.scale_pct.filter(|_| matches!(src, Kind::Image | Kind::Video)) {
        // Even width and height: yuv420 video encoders reject odd sizes.
        let scale = format!("scale=trunc(iw*{s}/200)*2:-2");
        match args.iter().position(|a| a == "-vf") {
            Some(i) => args[i + 1] = format!("{scale},{}", args[i + 1]),
            None => args.extend(["-vf".to_string(), scale]),
        }
    }
    if let Some(q) = params.quality {
        let (flag, value) = match t.as_str() {
            "jpg" => ("-q:v", scale_quality(q, 2, 31)),
            "webp" => ("-quality", q.to_string()),
            "avif" => ("-crf", scale_quality(q, 10, 55)),
            "mp4" | "mov" | "m4v" | "mkv" | "3gp" => ("-crf", scale_quality(q, 18, 40)),
            "webm" => ("-crf", scale_quality(q, 20, 50)),
            "mp3" => ("-q:a", scale_quality(q, 0, 9)),
            _ => ("", String::new()),
        };
        if let Some(i) = args.iter().position(|a| a == flag) {
            args[i + 1] = value;
        } else if !flag.is_empty() && t != "mp3" {
            args.extend([flag.to_string(), value]);
        }
    }
    args
}

/// ffmpeg's last lines -> one German sentence for the window; the raw line stays in brackets for the log.
fn friendly(tail: &[String]) -> String {
    let all = tail.join("\n");
    let says = |s: &str| all.contains(s);
    let reason = if says("No such file") {
        "Datei nicht gefunden"
    } else if says("Permission denied") {
        "Kein Zugriff (Datei gesperrt oder Ordner schreibgeschützt)"
    } else if says("No space left") {
        "Kein Speicherplatz mehr frei"
    } else if says("does not contain any stream") || says("matches no streams") {
        "Die Datei enthält keine passende Spur (zum Beispiel keinen Ton)"
    } else if says("Invalid data found") || says("could not find codec parameters") || says("Error opening input") {
        "Datei ist beschädigt oder kein unterstütztes Format"
    } else {
        "Konvertierung fehlgeschlagen"
    };
    match tail.last() {
        Some(raw) => format!("{reason} (ffmpeg: {})", raw.trim()),
        None => reason.to_string(),
    }
}

/// Windows toast: "foto.jpg ist fertig" / "12 Dateien sind fertig". Failing to show it never fails the job.
fn notify_done(app: &AppHandle, outs: &[PathBuf]) {
    use tauri_plugin_notification::NotificationExt;
    let body = match outs {
        [one] => format!("{} ist fertig", name_of(one)),
        many => format!("{} Dateien sind fertig", many.len()),
    };
    let folder = outs.first().map(|o| parent_of(o).to_string_lossy().into_owned()).unwrap_or_default();
    let _ = app.notification().builder().title("ClickConvert").body(format!("{body}\n{folder}")).show();
}

/// Runs one choice on all paths and stops at the first error (used by the tests; the app uses `convert`).
/// ZIP packs all of them into one archive; everything else works file by file. `report` gets 0..1 overall.
#[cfg(test)]
pub fn run_target(paths: &[PathBuf], target: &str, mut report: impl FnMut(f64)) -> Result<Vec<PathBuf>, String> {
    if target == ZIP {
        let out = zip_job(paths)?;
        report(1.0);
        return Ok(vec![out]);
    }
    let n = paths.len() as f64;
    let mut outs = Vec::new();
    for (i, path) in paths.iter().enumerate() {
        let mut sub = |p: f64| report((i as f64 + p) / n);
        let out = run_one(path, target, Params::default(), &mut sub)?;
        outs.extend(out);
        sub(1.0);
    }
    Ok(outs)
}

fn ffmpeg() -> OsString {
    if let Some(p) = std::env::var_os("CLICKCONVERT_FFMPEG") {
        return p;
    }
    let bundled = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("ffmpeg.exe")));
    match bundled {
        Some(p) if p.exists() => p.into_os_string(),
        _ => "ffmpeg".into(),
    }
}

fn name_of(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// `dir/stem.ext`, or `stem (1).ext`, `stem (2).ext` ... if taken. `ext` None = a folder.
pub fn unique_path(dir: &Path, stem: &str, ext: Option<&str>) -> PathBuf {
    let make = |suffix: String| match ext {
        Some(e) => dir.join(format!("{stem}{suffix}.{e}")),
        None => dir.join(format!("{stem}{suffix}")),
    };
    std::iter::once(String::new())
        .chain((1..).map(|n| format!(" ({n})")))
        .map(make)
        .find(|p| !p.exists())
        .expect("unbounded")
}

/// Moves a result without replacing a destination created by another process after `unique_path`.
fn move_no_replace(from: &Path, to: &Path) -> std::io::Result<()> {
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::MoveFileW;

    let from: Vec<u16> = from.as_os_str().encode_wide().chain(once(0)).collect();
    let to: Vec<u16> = to.as_os_str().encode_wide().chain(once(0)).collect();
    // SAFETY: both paths are NUL-terminated UTF-16 strings valid for the duration of this call.
    unsafe { MoveFileW(PCWSTR(from.as_ptr()), PCWSTR(to.as_ptr())) }.map_err(|_| std::io::Error::last_os_error())
}

/// Lets `make` write to a temp path in `dir`, then renames the result to a free `stem.ext`.
fn save_atomically(dir: &Path, stem: &str, ext: Option<&str>, make: impl FnOnce(&Path) -> Result<(), String>) -> Result<PathBuf, String> {
    let tmp = match ext {
        Some(e) => dir.join(format!("{stem}.rctmp-{}.{e}", std::process::id())),
        None => dir.join(format!("{stem}.rctmp-{}", std::process::id())),
    };
    let cleanup = |t: &Path| {
        let _ = if t.is_dir() { std::fs::remove_dir_all(t) } else { std::fs::remove_file(t) };
    };
    if let Err(e) = make(&tmp) {
        cleanup(&tmp);
        return Err(e);
    }
    loop {
        let out = unique_path(dir, stem, ext);
        match move_no_replace(&tmp, &out) {
            Ok(()) => return Ok(out),
            Err(_) if out.exists() => continue,
            Err(e) => {
                cleanup(&tmp);
                return Err(format!("could not save the result ({e})"));
            }
        }
    }
}

fn parent_of(p: &Path) -> &Path {
    p.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."))
}

/// One archive next to the first item: `holiday.zip` for one file, `<folder name>.zip` for several.
fn zip_job(paths: &[PathBuf]) -> Result<PathBuf, String> {
    let first = paths.first().ok_or("nothing to pack")?;
    let dir = parent_of(first);
    let stem = match paths {
        [one] if one.is_dir() => name_of(one),
        [one] => one.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Archive".into()),
        _ => dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Archive".into()),
    };
    save_atomically(dir, &stem, Some("zip"), |tmp| archive::zip_all(paths, tmp))
}

/// `pack.zip` -> folder `pack` (or `pack (1)`) next to it.
fn extract_job(zip: &Path) -> Result<PathBuf, String> {
    let stem = zip.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Extracted".into());
    save_atomically(parent_of(zip), &stem, None, |tmp| archive::extract(zip, tmp)).map_err(|e| format!("{}: {e}", name_of(zip)))
}

fn v(args: &[&str]) -> Vec<String> {
    args.iter().map(|s| s.to_string()).collect()
}

/// Encoder arguments for one target. Everything not listed uses ffmpeg's default for the extension.
fn encode_args(src: Kind, target: &str) -> Vec<String> {
    let t = target.to_ascii_lowercase();
    match (src, t.as_str()) {
        (Kind::Image, "jpg") => v(&["-frames:v", "1", "-vf", FLATTEN, "-q:v", "2"]),
        (Kind::Image, "webp") => v(&["-frames:v", "1", "-quality", "90"]),
        (Kind::Image, "avif") => v(&["-frames:v", "1", "-c:v", "libaom-av1", "-still-picture", "1", "-crf", "30"]),
        // PNG inside the ICO: ffmpeg's default 32-bit BMP icon reads back without alpha (bgr0).
        (Kind::Image, "ico") => v(&[
            "-frames:v", "1", "-vf",
            "scale='min(256,iw)':'min(256,ih)':force_original_aspect_ratio=decrease",
            "-c:v", "png", "-pix_fmt", "rgba",
        ]),
        (Kind::Image, _) => v(&["-frames:v", "1"]),
        (Kind::Video, "gif") => v(&[
            "-vf",
            "fps=12,scale='min(480,iw)':-1:flags=lanczos,split[a][b];[a]palettegen[p];[b][p]paletteuse",
            "-loop", "0",
        ]),
        // One representative frame (ffmpeg's thumbnail filter skips black and blurry frames).
        (Kind::Video, "jpg") => v(&["-vf", "thumbnail", "-frames:v", "1", "-q:v", "2"]),
        (Kind::Video, "png" | "webp") => v(&["-vf", "thumbnail", "-frames:v", "1"]),
        (Kind::Video, "mp4" | "mov" | "m4v" | "mkv") => {
            v(&["-c:v", "libx264", "-crf", "20", "-preset", "veryfast", "-pix_fmt", "yuv420p", "-c:a", "aac", "-movflags", "+faststart"])
        }
        (Kind::Video, "webm") => v(&["-c:v", "libvpx-vp9", "-b:v", "0", "-crf", "32", "-deadline", "realtime", "-cpu-used", "8", "-c:a", "libopus"]),
        (Kind::Video, "3gp") => v(&["-c:v", "libx264", "-profile:v", "baseline", "-pix_fmt", "yuv420p", "-c:a", "aac"]),
        (_, "mp3") => v(&["-vn", "-c:a", "libmp3lame", "-q:a", "2"]),
        (_, "m4a" | "aac") => v(&["-vn", "-c:a", "aac", "-b:a", "192k"]),
        (_, "wav") => v(&["-vn", "-c:a", "pcm_s16le"]),
        (_, "ogg") => v(&["-vn", "-c:a", "libvorbis", "-q:a", "5"]),
        (_, "opus") => v(&["-vn", "-c:a", "libopus", "-b:a", "128k"]),
        (_, "flac" | "aiff") => v(&["-vn"]),
        _ => vec![],
    }
}

/// Container change without re-encoding (MOV -> MP4 etc.): fast and lossless when the codecs fit.
fn can_try_stream_copy(src: Kind, target: &str) -> bool {
    src == Kind::Video && matches!(target.to_ascii_lowercase().as_str(), "mp4" | "mov" | "m4v" | "mkv")
}

/// Converts one file. `Ok(None)` when it already has the target format and no options change it
/// (with options, e.g. "JPG at 50 %" on a JPG, it becomes `name (1).jpg`; the original is never touched).
pub fn convert_one(input: &Path, target: &str, params: Params, mut report: impl FnMut(f64)) -> Result<Option<PathBuf>, String> {
    let name = name_of(input);
    let (src, label) = kind_of(input);
    let plain = params == Params::default();
    if label.eq_ignore_ascii_case(target) && plain {
        return Ok(None);
    }
    if !input.is_file() {
        return Err(format!("{name}: Datei nicht gefunden"));
    }
    let ext = target.to_ascii_lowercase();
    let dir = parent_of(input);
    let stem = input.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();

    let result = if src == Kind::Image && ext == "pdf" {
        save_atomically(dir, &stem, Some("pdf"), |tmp| image_to_pdf(input, tmp, params, &mut report))
    } else {
        let mut attempts = vec![];
        if plain && can_try_stream_copy(src, target) {
            attempts.push(v(&["-c", "copy"])); // options need a re-encode
        }
        attempts.push(with_params(encode_args(src, target), src, target, params));
        save_atomically(dir, &stem, Some(&ext), |tmp| {
            let mut last = String::from("Konvertierung fehlgeschlagen");
            for args in attempts {
                match run_ffmpeg(input, tmp, &args, &mut report) {
                    Ok(()) => return Ok(()),
                    Err(e) => {
                        let _ = std::fs::remove_file(tmp);
                        if CANCEL.load(Ordering::SeqCst) {
                            return Err(e); // a cancelled stream copy must not fall through to a re-encode
                        }
                        last = e;
                    }
                }
            }
            Err(last)
        })
    };
    result.map(Some).map_err(|e| format!("{name}: {e}"))
}

/// ffmpeg makes a JPEG (white behind transparency), pdf.rs wraps it into a one-page PDF.
fn image_to_pdf(input: &Path, out: &Path, params: Params, report: &mut impl FnMut(f64)) -> Result<(), String> {
    let jpg = out.with_extension("pdf-src.jpg");
    let args = with_params(encode_args(Kind::Image, "jpg"), Kind::Image, "jpg", params);
    let made = run_ffmpeg(input, &jpg, &args, report).and_then(|()| std::fs::read(&jpg).map_err(|e| e.to_string()));
    let _ = std::fs::remove_file(&jpg);
    let pdf = pdf::jpeg_to_pdf(&made?)?;
    std::fs::write(out, pdf).map_err(|e| e.to_string())
}

/// Kills `child` when the job is cancelled or ffmpeg stays silent for STALL. Returns why it killed, if it did.
fn watchdog(child: Arc<Mutex<std::process::Child>>, activity: Arc<Mutex<Instant>>, finished: Arc<AtomicBool>) -> std::thread::JoinHandle<Option<String>> {
    std::thread::spawn(move || {
        while !finished.load(Ordering::SeqCst) {
            let stalled = activity.lock().map(|t| t.elapsed() > STALL).unwrap_or(false);
            let reason = if CANCEL.load(Ordering::SeqCst) {
                Some(CANCELLED.to_string())
            } else if stalled {
                Some(format!("ffmpeg hat {} s nicht reagiert und wurde beendet", STALL.as_secs()))
            } else {
                None
            };
            if let Some(r) = reason {
                if let Ok(mut c) = child.lock() {
                    let _ = c.kill();
                }
                return Some(r);
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        None
    })
}

fn run_ffmpeg(input: &Path, output: &Path, args: &[String], report: &mut impl FnMut(f64)) -> Result<(), String> {
    let mut child = Command::new(ffmpeg())
        .args(["-hide_banner", "-nostdin", "-y", "-progress", "pipe:1", "-nostats", "-i"])
        .arg(input)
        .args(args)
        .arg(output)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("ffmpeg konnte nicht gestartet werden ({e})"))?;

    // stderr: total duration (for the percentage) and the last lines (for the error message).
    let duration_us = Arc::new(AtomicU64::new(0));
    let activity = Arc::new(Mutex::new(Instant::now()));
    let stderr = child.stderr.take().expect("piped");
    let stdout = child.stdout.take().expect("piped");
    let (dur, act) = (Arc::clone(&duration_us), Arc::clone(&activity));
    let tail = std::thread::spawn(move || {
        let mut last = Vec::new();
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            if let Ok(mut t) = act.lock() {
                *t = Instant::now();
            }
            if dur.load(Ordering::Relaxed) == 0 {
                if let Some(us) = parse_duration(&line) {
                    dur.store(us, Ordering::Relaxed);
                }
            }
            last.push(line);
            if last.len() > 6 {
                last.remove(0);
            }
        }
        last
    });

    let child = Arc::new(Mutex::new(child));
    let finished = Arc::new(AtomicBool::new(false));
    let killer = watchdog(Arc::clone(&child), Arc::clone(&activity), Arc::clone(&finished));
    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        if let Ok(mut t) = activity.lock() {
            *t = Instant::now();
        }
        if let Some(t) = line.strip_prefix("out_time_us=").and_then(|s| s.parse::<u64>().ok()) {
            let total = duration_us.load(Ordering::Relaxed);
            if total > 0 {
                report((t as f64 / total as f64).clamp(0.0, 0.99));
            }
        }
    }
    // stdout closed: ffmpeg exited or was killed. The watchdog never holds the lock across a wait.
    let status = child.lock().map_err(|_| "ffmpeg state lost".to_string())?.wait().map_err(|e| e.to_string())?;
    finished.store(true, Ordering::SeqCst);
    let killed = killer.join().ok().flatten();
    let last = tail.join().unwrap_or_default();
    match (status.success(), killed) {
        (_, Some(reason)) => Err(reason),
        (true, None) => Ok(()),
        (false, None) => Err(friendly(&last)),
    }
}

/// `  Duration: 00:01:02.50, start: ...` -> microseconds
fn parse_duration(line: &str) -> Option<u64> {
    let rest = line.trim_start().strip_prefix("Duration: ")?;
    let hms = rest.split(',').next()?;
    let mut parts = hms.split(':');
    let (h, m, s) = (parts.next()?.parse::<f64>().ok()?, parts.next()?.parse::<f64>().ok()?, parts.next()?.parse::<f64>().ok()?);
    Some(((h * 3600.0 + m * 60.0 + s) * 1_000_000.0) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::choices;

    #[test]
    fn duration_parses() {
        assert_eq!(parse_duration("  Duration: 00:01:02.50, start: 0.000000"), Some(62_500_000));
        assert_eq!(parse_duration("  Duration: N/A, start"), None);
    }

    #[test]
    fn output_name_never_overwrites() {
        let dir = std::env::temp_dir().join(format!("rc-name-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(unique_path(&dir, "holiday", Some("jpg")), dir.join("holiday.jpg"));
        std::fs::write(dir.join("holiday.jpg"), b"x").unwrap();
        assert_eq!(unique_path(&dir, "holiday", Some("jpg")), dir.join("holiday (1).jpg"));
        std::fs::create_dir(dir.join("pack")).unwrap();
        assert_eq!(unique_path(&dir, "pack", None), dir.join("pack (1)"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn no_replace_move_preserves_a_destination_created_by_another_process() {
        let dir = std::env::temp_dir().join(format!("rc-no-replace-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let tmp = dir.join("result.tmp");
        let out = dir.join("result.txt");
        std::fs::write(&tmp, b"new").unwrap();
        std::fs::write(&out, b"existing").unwrap();

        assert!(move_no_replace(&tmp, &out).is_err());
        assert_eq!(std::fs::read(&out).unwrap(), b"existing");
        assert_eq!(std::fs::read(&tmp).unwrap(), b"new");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// CANCEL is process-wide, so every test that runs ffmpeg through run_ffmpeg takes this lock.
    static FFMPEG_TESTS: Mutex<()> = Mutex::new(());
    fn serial() -> std::sync::MutexGuard<'static, ()> {
        FFMPEG_TESTS.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn make_sample(dir: &Path, name: &str, lavfi: &[&str]) -> PathBuf {
        let out = dir.join(name);
        let ok = Command::new(ffmpeg())
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args(lavfi)
            .arg(&out)
            .status()
            .expect("ffmpeg must be on PATH for this test")
            .success();
        assert!(ok, "could not create sample {name}");
        out
    }

    /// Every format id the picker offers for this file, across all groups.
    fn reachable(path: &Path) -> Vec<String> {
        let p = vec![path.to_string_lossy().into_owned()];
        let mut ids: Vec<String> = Vec::new();
        let settings = crate::config::Settings::default();
        for item in choices(&p, &settings, &[]).groups.into_iter().flat_map(|g| g.items) {
            if !ids.contains(&item.id) && item.id != crate::formats::MERGE_PDF {
                ids.push(item.id);
            }
        }
        ids
    }

    /// The picker is only allowed to offer what really converts.
    #[test]
    fn every_offered_target_converts() {
        let _serial = serial();
        let dir = std::env::temp_dir().join(format!("rc-caps-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let samples = [
            make_sample(&dir, "pic.png", &["-f", "lavfi", "-i", "testsrc2=size=321x241", "-frames:v", "1"]),
            make_sample(&dir, "clip.mov", &[
                "-f", "lavfi", "-i", "testsrc2=size=320x240:duration=1", "-f", "lavfi", "-i", "sine=duration=1",
                "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest",
            ]),
            make_sample(&dir, "tone.wav", &["-f", "lavfi", "-i", "sine=duration=1"]),
        ];
        let mut failures = vec![];
        let mut zips = vec![];
        for s in &samples {
            for t in reachable(s) {
                match run_target(std::slice::from_ref(s), &t, |_| {}) {
                    Ok(outs) if outs.len() == 1 && std::fs::metadata(&outs[0]).map(|m| m.len() > 0).unwrap_or(false) => {
                        if t == ZIP {
                            zips.push(outs[0].clone());
                        }
                    }
                    other => failures.push(format!("{} -> {t}: {other:?}", s.display())),
                }
            }
        }
        // The ZIPs just made must offer "Extract", and extracting must give the original back.
        for z in &zips {
            assert_eq!(reachable(z), [EXTRACT]);
            let outs = run_target(std::slice::from_ref(z), EXTRACT, |_| {}).expect("extract");
            assert!(outs[0].is_dir() && std::fs::read_dir(&outs[0]).unwrap().count() == 1);
        }
        let leftovers: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".rctmp-")).collect();
        std::fs::remove_dir_all(&dir).ok();
        assert!(leftovers.is_empty(), "temp files left behind");
        assert!(failures.is_empty(), "failed conversions:\n{}", failures.join("\n"));
    }

    #[test]
    fn transparency_turns_white_in_jpg() {
        let _serial = serial();
        let dir = std::env::temp_dir().join(format!("rc-alpha-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let png = make_sample(&dir, "clear.png", &["-f", "lavfi", "-i", "color=c=black@0.0:s=16x16,format=rgba", "-frames:v", "1"]);
        let jpg = convert_one(&png, "JPG", Params::default(), |_| {}).unwrap().unwrap();
        let px = Command::new(ffmpeg())
            .args(["-hide_banner", "-loglevel", "error", "-i"]).arg(&jpg)
            .args(["-f", "rawvideo", "-pix_fmt", "gray", "-frames:v", "1", "-"])
            .output().unwrap().stdout;
        std::fs::remove_dir_all(&dir).ok();
        assert!(!px.is_empty() && px.iter().all(|&b| b > 240), "transparent area should be white");
    }

    /// FileConverter's PNG -> ICO loses the background transparency; ours must keep it.
    #[test]
    fn ico_keeps_transparency() {
        let _serial = serial();
        let dir = std::env::temp_dir().join(format!("rc-ico-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let png = make_sample(&dir, "logo.png", &["-f", "lavfi", "-i", "color=c=red@0.0:s=32x32,format=rgba", "-frames:v", "1"]);
        let ico = convert_one(&png, "ICO", Params::default(), |_| {}).unwrap().unwrap();
        let px = Command::new(ffmpeg())
            .args(["-hide_banner", "-loglevel", "error", "-i"]).arg(&ico)
            .args(["-f", "rawvideo", "-pix_fmt", "rgba", "-frames:v", "1", "-"])
            .output().unwrap().stdout;
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(px.len(), 32 * 32 * 4);
        assert!(px.chunks(4).all(|p| p[3] == 0), "alpha must stay 0");
    }

    /// Cancel kills a running ffmpeg within a second, reports "abgebrochen" and leaves no temp file.
    #[test]
    fn cancel_stops_ffmpeg_and_cleans_up() {
        let _serial = serial();
        let dir = std::env::temp_dir().join(format!("rc-cancel-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let long = make_sample(&dir, "long.mp4", &[
            "-f", "lavfi", "-i", "testsrc2=size=640x480:duration=60", "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p",
        ]);
        let canceller = std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(400));
            CANCEL.store(true, Ordering::SeqCst);
        });
        let start = Instant::now();
        let result = convert_one(&long, "WebM", Params::default(), |_| {});
        canceller.join().unwrap();
        CANCEL.store(false, Ordering::SeqCst);
        let leftovers = std::fs::read_dir(&dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().contains(".rctmp-")).count();
        std::fs::remove_dir_all(&dir).ok();
        assert!(result.as_ref().is_err_and(|e| e.contains(CANCELLED)), "{result:?}");
        assert!(start.elapsed() < Duration::from_secs(3), "took {:?}", start.elapsed());
        assert_eq!(leftovers, 0);
    }

    #[test]
    fn options_map_onto_encoder_arguments() {
        let p = |q, s| Params { quality: q, scale_pct: s };
        let jpg = with_params(encode_args(Kind::Image, "JPG"), Kind::Image, "JPG", p(Some(100), Some(50)));
        let at = |a: &[String], f: &str| a[a.iter().position(|x| x == f).unwrap() + 1].clone();
        assert_eq!(at(&jpg, "-q:v"), "2", "best quality");
        assert!(at(&jpg, "-vf").starts_with("scale=trunc(iw*50/200)*2:-2,split"), "scale in front of the white flatten");
        assert_eq!(at(&with_params(encode_args(Kind::Image, "jpg"), Kind::Image, "jpg", p(Some(1), None)), "-q:v"), "31");
        assert_eq!(at(&with_params(encode_args(Kind::Video, "mp4"), Kind::Video, "mp4", p(Some(100), None)), "-crf"), "18");
        let wav = with_params(encode_args(Kind::Audio, "wav"), Kind::Audio, "wav", p(Some(50), Some(50)));
        assert_eq!(wav, encode_args(Kind::Audio, "wav"), "audio ignores size, WAV has no quality knob");
    }

    #[test]
    fn ffmpeg_errors_become_german_sentences() {
        let t = |s: &str| friendly(&[s.to_string()]);
        assert!(t("x.png: Invalid data found when processing input").starts_with("Datei ist beschädigt"));
        assert!(t("Output file does not contain any stream").starts_with("Die Datei enthält keine passende Spur"));
        assert!(t("weird").starts_with("Konvertierung fehlgeschlagen (ffmpeg: weird)"));
    }

    #[test]
    fn options_shrink_and_same_format_with_options_makes_a_copy() {
        let _serial = serial();
        let dir = std::env::temp_dir().join(format!("rc-opts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = make_sample(&dir, "big.jpg", &["-f", "lavfi", "-i", "testsrc2=size=800x600", "-frames:v", "1", "-q:v", "2"]);
        assert_eq!(convert_one(&src, "JPG", Params::default(), |_| {}).unwrap(), None, "same format, no options: skip");
        let out = convert_one(&src, "JPG", Params { quality: Some(40), scale_pct: Some(50) }, |_| {}).unwrap().unwrap();
        assert_eq!(out, dir.join("big (1).jpg"), "never overwrites the original");
        let size = Command::new("ffprobe").args(["-v", "error", "-show_entries", "stream=width,height", "-of", "csv=p=0"]).arg(&out).output().unwrap().stdout;
        assert_eq!(String::from_utf8_lossy(&size).trim(), "400,300");
        assert!(std::fs::metadata(&out).unwrap().len() < std::fs::metadata(&src).unwrap().len());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn several_images_become_one_pdf_named_after_the_folder() {
        let _serial = serial();
        let dir = std::env::temp_dir().join(format!("rc-merge-{}", std::process::id())).join("Urlaub");
        std::fs::create_dir_all(&dir).unwrap();
        let a = make_sample(&dir, "a.png", &["-f", "lavfi", "-i", "testsrc2=size=320x240", "-frames:v", "1"]);
        let b = make_sample(&dir, "b.png", &["-f", "lavfi", "-i", "testsrc2=size=240x320", "-frames:v", "1"]);
        let pdf = merge_pdf_job(&[a, b], Params::default(), |_| {}).unwrap();
        assert_eq!(pdf, dir.join("Urlaub.pdf"));
        let bytes = std::fs::read(&pdf).unwrap();
        assert_eq!(String::from_utf8_lossy(&bytes).matches("/Type /Page ").count(), 2);
        let leftovers = std::fs::read_dir(&dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().contains(".rctmp-")).count();
        std::fs::remove_dir_all(dir.parent().unwrap()).ok();
        assert_eq!(leftovers, 0);
    }

    #[test]
    fn mixed_selection_goes_into_one_zip_named_after_the_folder() {
        let dir = std::env::temp_dir().join(format!("rc-mixed-{}", std::process::id())).join("Holiday");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("notes.txt"), b"a").unwrap();
        std::fs::write(dir.join("report.docx"), b"b").unwrap();
        let outs = run_target(&[dir.join("notes.txt"), dir.join("report.docx")], ZIP, |_| {}).unwrap();
        assert_eq!(outs, [dir.join("Holiday.zip")]);
        std::fs::remove_dir_all(dir.parent().unwrap()).ok();
    }
}
