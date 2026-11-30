//! ZIP in both directions. Writing: files and whole folders (relative paths kept). Reading: entries
//! that would land outside the target folder ("zip slip", `..` or absolute paths) are skipped.

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

fn add(zip: &mut ZipWriter<File>, path: &Path, name: &str, opts: SimpleFileOptions) -> Result<(), String> {
    if path.is_dir() {
        zip.add_directory(format!("{name}/"), opts).map_err(|e| e.to_string())?;
        let mut entries: Vec<_> = std::fs::read_dir(path).map_err(|e| e.to_string())?.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let child = format!("{name}/{}", e.file_name().to_string_lossy());
            add(zip, &e.path(), &child, opts)?;
        }
        return Ok(());
    }
    zip.start_file(name, opts).map_err(|e| e.to_string())?;
    let mut f = File::open(path).map_err(|e| format!("{name}: {e}"))?;
    io::copy(&mut f, zip).map_err(|e| format!("{name}: {e}"))?;
    Ok(())
}

/// Packs all paths (files or folders) into one ZIP at `out`.
pub fn zip_all(paths: &[PathBuf], out: &Path) -> Result<(), String> {
    let file = File::create(out).map_err(|e| e.to_string())?;
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated).large_file(true);
    for p in paths {
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "file".into());
        add(&mut zip, p, &name, opts)?;
    }
    zip.finish().map_err(|e| e.to_string())?;
    Ok(())
}

/// Unpacks `zip_path` into the (new) folder `dest`.
pub fn extract(zip_path: &Path, dest: &Path) -> Result<(), String> {
    let file = File::open(zip_path).map_err(|e| e.to_string())?;
    let mut archive = ZipArchive::new(file).map_err(|e| format!("not a readable ZIP ({e})"))?;
    std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = entry.enclosed_name() else { continue }; // zip slip: never write outside dest
        let target = dest.join(rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut out = File::create(&target).map_err(|e| e.to_string())?;
        io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn round_trip_keeps_folders_and_skips_zip_slip() {
        let dir = std::env::temp_dir().join(format!("rc-zip-{}", std::process::id()));
        let src = dir.join("src");
        std::fs::create_dir_all(src.join("sub")).unwrap();
        std::fs::write(src.join("a.txt"), b"hello").unwrap();
        std::fs::write(src.join("sub").join("b.txt"), b"world").unwrap();

        let packed = dir.join("packed.zip");
        zip_all(&[src.join("a.txt"), src.join("sub")], &packed).unwrap();
        let out = dir.join("out");
        extract(&packed, &out).unwrap();
        assert_eq!(std::fs::read(out.join("a.txt")).unwrap(), b"hello");
        assert_eq!(std::fs::read(out.join("sub").join("b.txt")).unwrap(), b"world");

        // A hostile archive: one entry tries to climb out of the target folder.
        let evil = dir.join("evil.zip");
        let mut z = ZipWriter::new(File::create(&evil).unwrap());
        z.start_file("../escaped.txt", SimpleFileOptions::default()).unwrap();
        z.write_all(b"x").unwrap();
        z.start_file("ok.txt", SimpleFileOptions::default()).unwrap();
        z.write_all(b"y").unwrap();
        z.finish().unwrap();
        extract(&evil, &dir.join("evil-out")).unwrap();
        assert!(!dir.join("escaped.txt").exists());
        assert!(dir.join("evil-out").join("ok.txt").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
