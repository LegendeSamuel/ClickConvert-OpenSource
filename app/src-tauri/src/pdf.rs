//! Image -> single-page PDF without a PDF library: the image is re-encoded to JPEG (by the caller,
//! via ffmpeg) and embedded as-is with /DCTDecode. Page size = pixel size at 96 dpi.

use std::fmt::Write as _;

/// Width, height and colour components from a JPEG's SOF marker.
pub fn jpeg_info(jpg: &[u8]) -> Option<(u32, u32, u8)> {
    if jpg.get(..2)? != [0xFF, 0xD8] {
        return None;
    }
    let mut i = 2;
    while i + 9 < jpg.len() {
        if jpg[i] != 0xFF {
            return None;
        }
        let marker = jpg[i + 1];
        let len = u16::from_be_bytes([jpg[i + 2], jpg[i + 3]]) as usize;
        // SOF0..SOF15 carry the frame size; C4 (DHT), C8 (JPG), CC (DAC) share the range but do not.
        if (0xC0..=0xCF).contains(&marker) && ![0xC4, 0xC8, 0xCC].contains(&marker) {
            let h = u16::from_be_bytes([jpg[i + 5], jpg[i + 6]]) as u32;
            let w = u16::from_be_bytes([jpg[i + 7], jpg[i + 8]]) as u32;
            return Some((w, h, jpg[i + 9]));
        }
        i += 2 + len;
    }
    None
}

/// A complete PDF file containing the JPEG on one page.
pub fn jpeg_to_pdf(jpg: &[u8]) -> Result<Vec<u8>, String> {
    jpegs_to_pdf(&[jpg])
}

/// One PDF, one page per JPEG, in the given order. Each page has the image's size at 96 dpi.
/// Objects: 1 catalog, 2 pages, then per page i: page 3+3i, image 4+3i, content 5+3i.
pub fn jpegs_to_pdf(jpgs: &[&[u8]]) -> Result<Vec<u8>, String> {
    if jpgs.is_empty() {
        return Err("no images".into());
    }
    let mut out: Vec<u8> = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::new();
    let mut obj = |out: &mut Vec<u8>, body: &[u8]| {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", offsets.len()).as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    };
    let kids: Vec<String> = (0..jpgs.len()).map(|i| format!("{} 0 R", 3 + 3 * i)).collect();
    obj(&mut out, b"<< /Type /Catalog /Pages 2 0 R >>");
    obj(&mut out, format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), jpgs.len()).as_bytes());
    for (i, jpg) in jpgs.iter().enumerate() {
        let (w, h, comps) = jpeg_info(jpg).ok_or("not a readable JPEG")?;
        let space = match comps {
            1 => "DeviceGray",
            3 => "DeviceRGB",
            4 => "DeviceCMYK",
            _ => return Err(format!("unsupported JPEG with {comps} colour components")),
        };
        let (pw, ph) = (w as f64 * 0.75, h as f64 * 0.75); // px at 96 dpi -> pt
        let content = format!("q {pw:.2} 0 0 {ph:.2} 0 0 cm /Im0 Do Q");
        let (img, cnt) = (4 + 3 * i, 5 + 3 * i);
        obj(&mut out, format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {pw:.2} {ph:.2}] /Resources << /XObject << /Im0 {img} 0 R >> >> /Contents {cnt} 0 R >>").as_bytes());
        let mut image = format!("<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /{space} /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n", jpg.len()).into_bytes();
        image.extend_from_slice(jpg);
        image.extend_from_slice(b"\nendstream");
        obj(&mut out, &image);
        obj(&mut out, format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()).as_bytes());
    }

    let xref = out.len();
    let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1);
    for o in &offsets {
        let _ = writeln!(table, "{o:010} 00000 n ");
    }
    let _ = write!(table, "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", offsets.len() + 1);
    out.extend_from_slice(table.as_bytes());
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Smallest useful JPEG header: SOI, an APP0 segment, then SOF0 with 3x2 px and 3 components.
    const HEAD: &[u8] = &[
        0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0x00, 0x00, 0xFF, 0xC0, 0x00, 0x11, 0x08, 0x00, 0x02, 0x00, 0x03, 0x03,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xFF, 0xD9,
    ];

    #[test]
    fn reads_size_from_sof() {
        assert_eq!(jpeg_info(HEAD), Some((3, 2, 3)));
        assert_eq!(jpeg_info(b"not a jpeg"), None);
    }

    #[test]
    fn xref_points_at_every_object() {
        // Byte offsets: the file holds binary (JPEG data), so it must not be read as text.
        let pdf = jpeg_to_pdf(HEAD).unwrap();
        assert!(pdf.starts_with(b"%PDF-1.4") && pdf.ends_with(b"%%EOF\n"));
        let tail_at = pdf.windows(10).rposition(|w| w == b"startxref\n").unwrap();
        let tail = std::str::from_utf8(&pdf[tail_at..]).unwrap();
        let start: usize = tail.lines().nth(1).unwrap().parse().unwrap();
        let table = std::str::from_utf8(&pdf[start..]).unwrap();
        assert!(table.starts_with("xref"));
        for (n, line) in table.lines().skip(3).take(5).enumerate() {
            let off: usize = line[..10].parse().unwrap();
            assert!(pdf[off..].starts_with(format!("{} 0 obj", n + 1).as_bytes()), "object {} misplaced", n + 1);
        }
    }

    #[test]
    fn several_images_become_pages_in_order() {
        let pdf = jpegs_to_pdf(&[HEAD, HEAD, HEAD]).unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/Kids [3 0 R 6 0 R 9 0 R] /Count 3"));
        assert_eq!(text.matches("/Type /Page ").count(), 3);
        assert!(text.contains("/Size 12 "), "catalog + pages + 3 x 3 objects + free entry");
        assert!(jpegs_to_pdf(&[]).is_err());
    }
}
