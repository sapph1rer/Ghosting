//! Strips what a photo, video or sound says besides its content: GPS position, camera, dates, comments.
//! Works on the container, so nothing is re-encoded. Unknown or damaged files pass unchanged.
// shortcut: tracked changes and comments inside a document keep their author's name, and a signed or encrypted PDF
// is sent as it is; removing those would change the document itself.
use std::io::{Cursor, Read, Write};

/// The cleaned bytes and a neutral name, or None if this isn't a media type we know how to clean.
pub fn clean(name: &str, data: &[u8]) -> Option<(String, Vec<u8>)> {
    let (kind, out) = if data.starts_with(&[0xFF, 0xD8, 0xFF]) {
        ("photo", jpeg(data)?)
    } else if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        ("photo", png(data)?)
    } else if data.starts_with(b"GIF8") {
        ("photo", gif(data)?)
    } else if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP") {
        ("photo", riff(data)?)
    } else if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WAVE") {
        ("audio", riff(data)?)
    } else if data.get(4..8) == Some(b"ftyp") && matches!(data.get(8..12), Some(b"heic" | b"heix" | b"hevc" | b"mif1" | b"avif" | b"avis" | b"msf1")) {
        ("photo", heif(data)?)
    } else if data.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        ("video", webm(data)?)
    } else if data.starts_with(b"OggS") {
        ("audio", ogg(data)?)
    } else if data.starts_with(b"fLaC") {
        ("audio", flac(data)?)
    } else if data.starts_with(b"%PDF-") {
        return Some((name.into(), pdf(data)?)); // a document's name is what people look for
    } else if data.starts_with(b"PK\x03\x04") {
        return Some((name.into(), office(data)?));
    } else if data.get(4..8) == Some(b"ftyp") {
        ("video", mp4(data)?)
    } else if data.starts_with(b"ID3") || (data.first() == Some(&0xFF) && data.get(1).is_some_and(|b| b & 0xE0 == 0xE0) && name.to_lowercase().ends_with(".mp3")) {
        ("audio", mp3(data)?)
    } else {
        return None;
    };
    let ext: String = name.rsplit_once('.').map_or("", |e| e.1).chars().filter(char::is_ascii_alphanumeric).take(5).collect::<String>().to_lowercase();
    let kind = match ext.as_str() {
        _ if name.starts_with("voice_") => "voice",
        "m4a" | "aac" | "weba" | "mka" => "audio",
        "ogv" => "video",
        _ => kind,
    };
    let id: String = crate::store::random::<4>().iter().map(|b| format!("{b:02x}")).collect();
    Some((if ext.is_empty() { format!("{kind}_{id}") } else { format!("{kind}_{id}.{ext}") }, out))
}

/// Width and height, from the frame header.
pub fn jpeg_size(d: &[u8]) -> Option<(usize, usize)> {
    let word = |at: usize| Some(usize::from(*d.get(at)?) << 8 | usize::from(*d.get(at + 1)?));
    let mut at = d.starts_with(&[0xFF, 0xD8]).then_some(2)?;
    loop {
        let (0xFF, kind) = (*d.get(at)?, *d.get(at + 1)?) else { return None };
        match kind {
            0xFF => at += 1, // padding
            0xC0..=0xCF if !matches!(kind, 0xC4 | 0xC8 | 0xCC) => return Some((word(at + 7)?, word(at + 5)?)),
            // No frame before the picture data: nothing a decoder should see.
            0x00 | 0x01 | 0xD0..=0xDA => return None,
            _ => at += 2 + word(at + 2)?,
        }
    }
}

fn be32(d: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_be_bytes(d.get(at..at + 4)?.try_into().ok()?) as usize)
}

/// Orientation (1..=8) from an EXIF segment body starting at "Exif\0\0".
fn orientation(seg: &[u8]) -> Option<u8> {
    let t = seg.strip_prefix(b"Exif\0\0")?;
    let le = t.starts_with(b"II");
    let n16 = |at: usize| Some(if le { u16::from_le_bytes(t.get(at..at + 2)?.try_into().ok()?) } else { u16::from_be_bytes(t.get(at..at + 2)?.try_into().ok()?) });
    let n32 = |at: usize| Some(if le { u32::from_le_bytes(t.get(at..at + 4)?.try_into().ok()?) } else { u32::from_be_bytes(t.get(at..at + 4)?.try_into().ok()?) } as usize);
    let ifd = n32(4)?;
    (0..n16(ifd)? as usize).map(|i| ifd + 2 + i * 12).find(|&e| n16(e) == Some(0x0112)).and_then(|e| n16(e + 8)).filter(|o| (1..=8).contains(o)).map(|o| o as u8)
}

fn jpeg(d: &[u8]) -> Option<Vec<u8>> {
    let mut out = vec![0xFF, 0xD8];
    let mut at = 2;
    loop {
        if *d.get(at)? != 0xFF {
            return None;
        }
        let m = *d.get(at + 1)?;
        if m == 0xFF {
            at += 1; // fill byte
            continue;
        }
        let len = u16::from_be_bytes(d.get(at + 2..at + 4)?.try_into().ok()?) as usize;
        let end = at + 2 + len;
        let seg = d.get(at + 4..end)?;
        match m {
            // Pictures would show sideways without it, so the orientation alone survives.
            0xE1 => {
                if let Some(o) = orientation(seg) {
                    out.extend([0xFF, 0xE1, 0, 34]);
                    out.extend(b"Exif\0\0MM\0\x2A\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0");
                    out.extend([o, 0, 0, 0, 0, 0, 0]);
                }
            }
            // Keep JFIF, colour profile (ICC) and Adobe colour transform; drop other app data and comments.
            0xE2 if seg.starts_with(b"ICC_PROFILE\0") => out.extend(&d[at..end]),
            0xE0 | 0xEE => out.extend(&d[at..end]),
            0xE1..=0xEF | 0xFE => {}
            _ => out.extend(&d[at..end]),
        }
        at = end;
        if m == 0xDA {
            // Scan data to the end marker; what phones append after it (motion photos, depth maps) goes too.
            let stop = scan_end(d, at)?;
            out.extend(&d[at..stop]);
            if d.get(stop + 1) == Some(&0xD9) {
                out.extend([0xFF, 0xD9]);
                return Some(out);
            }
            at = stop;
        }
    }
}

/// Where the entropy-coded data ends: the next marker that isn't a stuffed byte or a restart.
fn scan_end(d: &[u8], mut at: usize) -> Option<usize> {
    loop {
        if *d.get(at)? == 0xFF && !matches!(*d.get(at + 1)?, 0 | 0xFF | 0xD0..=0xD7) {
            return Some(at);
        }
        at += 1;
    }
}

fn png(d: &[u8]) -> Option<Vec<u8>> {
    let mut out = d[..8].to_vec();
    let mut at = 8usize;
    loop {
        let end = at.checked_add(be32(d, at)?)?.checked_add(12)?;
        let chunk = d.get(at..end)?;
        let kind = &chunk[4..8];
        if !matches!(kind, b"tEXt" | b"zTXt" | b"iTXt" | b"eXIf" | b"tIME") {
            out.extend(chunk);
        }
        if kind == b"IEND" {
            return Some(out);
        }
        at = end;
    }
}

fn gif(d: &[u8]) -> Option<Vec<u8>> {
    let table = |flags: u8| if flags & 0x80 != 0 { 3 << ((flags & 7) + 1) } else { 0 };
    let blocks = |mut at: usize| loop {
        let n = *d.get(at)? as usize;
        at += 1 + n;
        if n == 0 {
            return Some(at);
        }
    };
    let mut at = 13 + table(*d.get(10)?);
    let mut out = d.get(..at)?.to_vec();
    loop {
        let start = at;
        let keep = match *d.get(at)? {
            0x3B => {
                out.push(0x3B);
                return Some(out);
            }
            0x2C => {
                at = blocks(at + 10 + table(*d.get(at + 9)?) + 1)?;
                true
            }
            0x21 => {
                let label = *d.get(at + 1)?;
                // The looping extension is the one application block worth keeping.
                let keep = label == 0xF9 || label == 0x01 || (label == 0xFF && d.get(at + 3..at + 14) == Some(b"NETSCAPE2.0"));
                at = blocks(at + 2)?;
                keep
            }
            _ => return None,
        };
        if keep {
            out.extend(d.get(start..at)?);
        }
    }
}

/// WebP and WAV.
fn riff(d: &[u8]) -> Option<Vec<u8>> {
    let mut out = d[..12].to_vec();
    let mut at = 12;
    while at < d.len() {
        let len = u32::from_le_bytes(d.get(at + 4..at + 8)?.try_into().ok()?) as usize;
        let end = at.checked_add(8 + (len & 1))?.checked_add(len)?;
        let kind = &d[at..at + 4];
        if !matches!(kind, b"EXIF" | b"XMP " | b"LIST" | b"bext" | b"iXML" | b"_PMX" | b"id3 " | b"ID3 " | b"cart") {
            let from = out.len();
            out.extend(d.get(at..end.min(d.len()))?);
            if kind == b"VP8X" {
                *out.get_mut(from + 8)? &= !0b1100; // "has EXIF" and "has XMP"
            }
        }
        at = end;
    }
    let size = (out.len() - 8) as u32;
    out[4..8].copy_from_slice(&size.to_le_bytes());
    Some(out)
}

/// MP4, MOV, M4A, 3GP. Metadata boxes become `free` space and dates zero, so no offset in the file moves.
fn mp4(d: &[u8]) -> Option<Vec<u8>> {
    let mut out = d.to_vec();
    boxes(&mut out, 0, d.len(), 0)?;
    Some(out)
}

fn boxes(d: &mut [u8], mut at: usize, end: usize, depth: u8) -> Option<()> {
    while at + 8 <= end {
        let (head, len) = match be32(d, at)? {
            0 => (8, end - at),
            1 => (16, usize::try_from(u64::from_be_bytes(d.get(at + 8..at + 16)?.try_into().ok()?)).ok()?),
            n => (8, n),
        };
        let stop = at.checked_add(len).filter(|s| len >= head && *s <= end)?;
        let kind: [u8; 4] = d[at + 4..at + 8].try_into().ok()?;
        match &kind {
            b"moov" | b"trak" | b"mdia" | b"moof" | b"traf" if depth < 6 => boxes(d, at + head, stop, depth + 1)?,
            b"udta" | b"meta" | b"uuid" => {
                d[at + 4..at + 8].copy_from_slice(b"free");
                d[at + head..stop].fill(0);
            }
            // version, flags, then creation and modification time (32 or 64 bit)
            b"mvhd" | b"tkhd" | b"mdhd" => {
                let n = if *d.get(at + head)? == 1 { 16 } else { 8 };
                d.get_mut(at + head + 4..at + head + 4 + n)?.fill(0);
            }
            _ => {}
        }
        at = stop;
    }
    Some(())
}

/// HEIC and AVIF. EXIF and XMP are items whose place is listed in the file; they are blanked where they are.
/// The picture's orientation is stored separately and stays.
fn heif(d: &[u8]) -> Option<Vec<u8>> {
    let mut out = d.to_vec();
    let mut at = 0;
    while at + 8 <= d.len() {
        let (head, len) = match be32(d, at)? {
            0 => (8, d.len() - at),
            1 => (16, usize::try_from(u64::from_be_bytes(d.get(at + 8..at + 16)?.try_into().ok()?)).ok()?),
            n => (8, n),
        };
        let stop = at.checked_add(len).filter(|s| len >= head && *s <= d.len())?;
        match &d[at + 4..at + 8] {
            b"ftyp" | b"mdat" | b"free" | b"idat" => {}
            b"moov" => boxes(&mut out, at, stop, 0)?,
            b"meta" => {
                for (from, to) in heif_hidden(d, at + head + 4, stop)? {
                    out.get_mut(from..to)?.fill(0);
                }
            }
            // Motion photo clips and maker's own boxes.
            _ => {
                out[at + 4..at + 8].copy_from_slice(b"free");
                out[at + head..stop].fill(0);
            }
        }
        at = stop;
    }
    Some(out)
}

/// Byte ranges of the EXIF and XMP items described by a `meta` box's content.
fn heif_hidden(d: &[u8], mut at: usize, end: usize) -> Option<Vec<(usize, usize)>> {
    let be = |at: usize, n: usize| Some(d.get(at..at.checked_add(n)?)?.iter().fold(0usize, |v, b| v << 8 | *b as usize));
    let (mut ids, mut iloc, mut idat) = (vec![], None, 0);
    while at + 8 <= end {
        let len = be32(d, at)?;
        let stop = at.checked_add(len).filter(|s| len >= 8 && *s <= end)?;
        match &d[at + 4..at + 8] {
            b"iloc" => iloc = Some(at + 8),
            b"idat" => idat = at + 8,
            b"iinf" => {
                let mut e = at + if *d.get(at + 8)? == 0 { 14 } else { 16 };
                while e + 8 <= stop {
                    let n = be32(d, e).filter(|n| *n >= 8)?;
                    let wide = match *d.get(e + 8)? {
                        2 => 2,
                        3 => 4,
                        _ => return None, // older entries don't say what they are
                    };
                    let kind = d.get(e + 14 + wide..e + 18 + wide)?;
                    if matches!(kind, b"Exif" | b"mime" | b"uri ") {
                        ids.push(be(e + 12, wide)?);
                    }
                    e += n;
                }
            }
            _ => {}
        }
        at = stop;
    }
    if ids.is_empty() {
        return Some(vec![]);
    }
    let mut p = iloc?;
    let version = *d.get(p)?;
    let sizes = be(p + 4, 2)?;
    let (off, len, base, index) = (sizes >> 12, sizes >> 8 & 15, sizes >> 4 & 15, if version == 0 { 0 } else { sizes & 15 });
    if [off, len, base, index].iter().any(|n| *n > 8) {
        return None;
    }
    let wide = if version < 2 { 2 } else { 4 };
    let count = be(p + 6, wide)?;
    p += 6 + wide;
    let mut hidden = vec![];
    for _ in 0..count {
        let id = be(p, wide)?;
        p += wide;
        let in_idat = version > 0 && {
            p += 2;
            be(p - 2, 2)? & 15 == 1
        };
        let start = be(p + 2, base)?.checked_add(if in_idat { idat } else { 0 })?;
        let extents = be(p + 2 + base, 2)?;
        if index + off + len == 0 && extents > 1 {
            return None; // it takes no room in the file to claim millions of these
        }
        p += 4 + base;
        for _ in 0..extents {
            let from = start.checked_add(be(p + index, off)?)?;
            let to = from.checked_add(be(p + index + off, len)?)?;
            p += index + off + len;
            if ids.contains(&id) {
                hidden.push((from, to));
            }
        }
    }
    Some(hidden)
}

/// WebM and Matroska. Tags, attachments, titles and dates become empty space of the same size, so seeking still works.
fn webm(d: &[u8]) -> Option<Vec<u8>> {
    let mut out = d.to_vec();
    let mut at = 0;
    while at < d.len() {
        let id_len = d[at].leading_zeros() as usize + 1;
        let first = *d.get(at + id_len)?;
        let size_len = first.leading_zeros() as usize + 1;
        if id_len > 4 || size_len > 8 {
            return None;
        }
        let id = d[at..at + id_len].iter().fold(0u32, |v, b| v << 8 | *b as u32);
        let size = d.get(at + id_len..at + id_len + size_len)?.iter().skip(1).fold((first as u64) & ((1u64 << (8 - size_len)) - 1), |v, b| v << 8 | *b as u64);
        let unknown = size == (1u64 << (7 * size_len)) - 1;
        let body = at + id_len + size_len;
        // Segment, Info, Tracks, TrackEntry, Cluster: look inside, one after the other.
        if matches!(id, 0x18538067 | 0x1549A966 | 0x1654AE6B | 0xAE | 0x1F43B675) {
            at = body;
            continue;
        }
        if unknown {
            return None;
        }
        // The last one may be cut off when a recording stopped abruptly.
        let stop = body.saturating_add(usize::try_from(size).ok()?).min(d.len());
        match id {
            // Tags, attachments, date, title, file names, unique ids of this and related files, track name, checksum
            0x1254C367 | 0x1941A469 | 0x4461 | 0x7BA9 | 0x7384 | 0x3C83AB | 0x3E83BB | 0x73A4 | 0x3CB923 | 0x3EB923 | 0x536E | 0xBF => {
                let n = stop - at;
                out[at..stop].fill(0);
                out[at] = 0xEC;
                if n >= 9 {
                    out[at + 1..at + 9].copy_from_slice(&((n - 9) as u64 | 1 << 56).to_be_bytes());
                } else {
                    out[at + 1] = 0x80 | (n - 2) as u8;
                }
            }
            // The programs that made it. These must exist, so only the text goes.
            0x4D80 | 0x5741 => out[body..stop].fill(0),
            _ => {}
        }
        at = stop;
    }
    Some(out)
}

/// Vorbis, Opus: every stream's second packet holds the comments. It keeps its length, so no page moves.
fn ogg(d: &[u8]) -> Option<Vec<u8>> {
    let mut out = d.to_vec();
    let mut streams: std::collections::HashMap<[u8; 4], (usize, Vec<usize>)> = Default::default();
    let (mut pages, mut at) = (vec![], 0);
    while at < d.len() {
        let head = d.get(at..at + 27).filter(|h| h.starts_with(b"OggS"))?;
        let table = d.get(at + 27..at + 27 + head[26] as usize)?;
        let (packet, bytes) = streams.entry(head[14..18].try_into().ok()?).or_default();
        let mut p = at + 27 + table.len();
        for n in table {
            if *packet == 1 {
                bytes.extend(p..p + *n as usize);
            }
            p += *n as usize;
            *packet += (*n < 255) as usize;
        }
        d.get(at..p)?;
        pages.push((at, p));
        at = p;
    }
    for (_, bytes) in streams.values() {
        let text: Vec<u8> = bytes.iter().map(|i| d[*i]).collect();
        let head = if text.starts_with(b"\x03vorbis") {
            7
        } else if text.starts_with(b"OpusTags") {
            8
        } else {
            return None; // Theora, FLAC, Speex: not something we know
        };
        // No vendor, no comments, and for Vorbis the bit that ends the packet.
        let mut new = vec![0; text.len()];
        new[..head].copy_from_slice(&text[..head]);
        *new.get_mut(head + 8)? = (head == 7) as u8;
        bytes.iter().zip(new).for_each(|(i, b)| out[*i] = b);
    }
    for (from, to) in pages {
        out[from + 22..from + 26].fill(0);
        let crc = out[from..to].iter().fold(0u32, |c, b| (0..8).fold(c ^ (*b as u32) << 24, |c, _| if c >> 31 == 1 { c << 1 ^ 0x04C1_1DB7 } else { c << 1 }));
        out[from + 22..from + 26].copy_from_slice(&crc.to_le_bytes());
    }
    Some(out)
}

/// Keeps the stream description and seek table; drops comments, cover picture and application data.
fn flac(d: &[u8]) -> Option<Vec<u8>> {
    let mut out = d[..4].to_vec();
    let (mut at, mut last) = (4, 4);
    loop {
        let head = be32(d, at)?;
        let end = at + 4 + (head & 0xFF_FFFF);
        if matches!(head >> 24 & 0x7F, 0 | 3) {
            last = out.len();
            out.extend(d.get(at..end)?);
            out[last] &= 0x7F;
        }
        at = end;
        if head >> 31 == 1 {
            break;
        }
    }
    *out.get_mut(last)? |= 0x80;
    out.extend(d.get(at..)?);
    Some(out)
}

/// Author, program, dates, and what was there before the last edit.
fn pdf(d: &[u8]) -> Option<Vec<u8>> {
    if d.windows(10).any(|w| w == b"/ByteRange") {
        return None; // signed
    }
    let mut doc = lopdf::Document::load_mem(d).ok()?;
    if doc.is_encrypted() || doc.trailer.has(b"Encrypt") {
        return None;
    }
    doc.trailer.remove(b"Info");
    doc.trailer.remove(b"ID");
    for o in doc.objects.values_mut() {
        let dict = match o {
            lopdf::Object::Dictionary(d) => d,
            lopdf::Object::Stream(s) => &mut s.dict,
            _ => continue,
        };
        for k in [&b"Metadata"[..], b"PieceInfo", b"LastModified"] {
            dict.remove(k);
        }
    }
    doc.prune_objects();
    let mut out = vec![];
    doc.save_to(&mut out).ok()?;
    Some(out)
}

/// Word, Excel, PowerPoint, OpenDocument, EPUB: a zip with the author in known places and photos inside.
fn office(d: &[u8]) -> Option<Vec<u8>> {
    const MAX: u64 = 512 << 20;
    let mut zip = zip::ZipArchive::new(Cursor::new(d)).ok()?;
    if !zip.file_names().any(|n| n.is_ok_and(|n| n == "[Content_Types].xml" || n == "mimetype")) {
        return None;
    }
    let mut out = zip::ZipWriter::new(Cursor::new(vec![]));
    let mut left = MAX;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).ok()?;
        let name = f.name().ok()?.to_string();
        let plain = zip::write::SimpleFileOptions::default().compression_method(f.compression()).last_modified_time(zip::DateTime::default());
        if f.is_dir() {
            out.add_directory(name, plain).ok()?;
            continue;
        }
        let mut data = vec![];
        (&mut f).take(left).read_to_end(&mut data).ok()?;
        left = left.checked_sub(data.len() as u64).filter(|n| *n > 0)?;
        let data = match name.as_str() {
            "docProps/core.xml" => br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties"/>"#.to_vec(),
            "docProps/app.xml" => br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties"/>"#.to_vec(),
            "docProps/custom.xml" => br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/custom-properties"/>"#.to_vec(),
            "meta.xml" => br#"<?xml version="1.0" encoding="UTF-8"?><office:document-meta xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" office:version="1.2"><office:meta/></office:document-meta>"#.to_vec(),
            // Photos only: a document inside a document stays as it is.
            _ if !data.starts_with(b"PK") && !data.starts_with(b"%PDF") => clean(&name, &data).map_or(data, |c| c.1),
            _ => data,
        };
        out.start_file(name, plain).ok()?;
        out.write_all(&data).ok()?;
    }
    Some(out.finish().ok()?.into_inner())
}

fn mp3(d: &[u8]) -> Option<Vec<u8>> {
    let mut body = d;
    while body.starts_with(b"ID3") {
        let size = body.get(6..10)?.iter().fold(0usize, |n, b| n << 7 | (*b & 0x7F) as usize);
        let footer = if body[5] & 0x10 != 0 { 10 } else { 0 };
        body = body.get(10 + size + footer..)?;
    }
    if body.len() >= 128 && body[body.len() - 128..].starts_with(b"TAG") {
        body = &body[..body.len() - 128];
    }
    Some(body.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has(d: &[u8], needle: &[u8]) -> bool {
        d.windows(needle.len()).any(|w| w == needle)
    }

    #[test]
    fn metadata_goes_and_content_stays() {
        // JPEG: EXIF with orientation 6 and a secret, a comment, a scan, and a trailer after the end marker
        let mut tiff = b"Exif\0\0II\x2A\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0".to_vec();
        tiff.extend(b"GPS-SECRET");
        let mut j = vec![0xFF, 0xD8, 0xFF, 0xE1];
        j.extend(((tiff.len() + 2) as u16).to_be_bytes());
        j.extend(&tiff);
        j.extend(b"\xFF\xFE\0\x08SECRET\xFF\xDA\0\x04ab\x01\xFF\0\x02\xFF\xD9TRAILER-SECRET");
        let (name, out) = clean("IMG_2026_home.JPG", &j).unwrap();
        assert!(name.starts_with("photo_") && name.ends_with(".jpg") && !name.contains("home"));
        assert!(!has(&out, b"SECRET") && out.ends_with(b"ab\x01\xFF\0\x02\xFF\xD9"));
        let exif = 6;
        assert_eq!(orientation(&out[exif..]), Some(6), "still the right way up");
        assert_eq!(out[4..6], [0, 34]);
        assert_eq!(out[2 + 2 + 34..][..2], [0xFF, 0xDA], "segment length matches");

        let mut p = b"\x89PNG\r\n\x1a\n".to_vec();
        for (k, v) in [(b"IHDR", b"head"), (b"tEXt", b"SECR"), (b"IEND", b"    ")] {
            p.extend(4u32.to_be_bytes());
            p.extend(k);
            p.extend(v);
            p.extend([0; 4]);
        }
        let (_, out) = clean("a.png", &p).unwrap();
        assert!(has(&out, b"head") && !has(&out, b"SECR"));

        let g = b"GIF89a\x01\0\x01\0\0\0\0\x21\xFE\x06SECRET\0\x21\xFF\x0BNETSCAPE2.0\x03\x01\0\0\0\x2C\0\0\0\0\x01\0\x01\0\0\x02\x02DD\0\x3B";
        let (_, out) = clean("a.gif", g).unwrap();
        assert!(has(&out, b"NETSCAPE2.0") && has(&out, b"DD") && !has(&out, b"SECRET"));

        let bx = |k: &[u8], v: &[u8]| [&((v.len() + 8) as u32).to_be_bytes(), k, v].concat();
        let mvhd = bx(b"mvhd", &[&[0, 0, 0, 0][..], &[9; 8], b"rest"].concat());
        let v = [bx(b"ftyp", b"isom"), bx(b"moov", &[mvhd, bx(b"udta", b"+13.7+100.5/SECRET")].concat()), bx(b"mdat", b"frames")].concat();
        let (name, out) = clean("trip.mp4", &v).unwrap();
        assert!(name.starts_with("video_") && out.len() == v.len());
        assert!(!has(&out, b"SECRET") && !has(&out, &[9; 8]) && has(&out, b"rest") && has(&out, b"frames"));

        // HEIC: item 1 is the picture, item 2 the EXIF, item 3 XMP inside `idat`
        let infe = |id: u8, k: &[u8]| bx(b"infe", &[&[2, 0, 0, 0, 0, id, 0, 0], k, b"\0"].concat());
        let iinf = bx(b"iinf", &[&[0, 0, 0, 0, 0, 3][..], &infe(1, b"hvc1"), &infe(2, b"Exif"), &infe(3, b"mime")].concat());
        let heic = |mdat: u32| {
            let item = |id: u8, method: u8, off: u32, len: u32| [&[0, id, 0, method, 0, 0, 0, 1][..], &off.to_be_bytes(), &len.to_be_bytes()].concat();
            let iloc = bx(b"iloc", &[&[1, 0, 0, 0, 0x44, 0, 0, 3][..], &item(1, 0, mdat, 5), &item(2, 0, mdat + 5, 6), &item(3, 1, 0, 6)].concat());
            let meta = bx(b"meta", &[&[0; 4][..], &iinf, &iloc, &bx(b"idat", b"SECRETrest")].concat());
            [bx(b"ftyp", b"heic"), meta, bx(b"mpvd", b"SECRET"), bx(b"mdat", b"imageSECRET")].concat()
        };
        let start = heic(0).len() as u32 - 11;
        let h = heic(start);
        let (name, out) = clean("IMG_1.HEIC", &h).unwrap();
        assert!(name.ends_with(".heic") && out.len() == h.len());
        assert!(!has(&out, b"SECRET") && has(&out, b"image") && has(&out, b"rest"));

        // WebM: Segment of unknown size, Info with title and writing app, a cluster, tags
        let el = |id: &[u8], v: &[u8]| [id, &[0x80 | v.len() as u8], v].concat();
        let info = el(&[0x15, 0x49, 0xA9, 0x66], &[el(&[0x7B, 0xA9], b"SECRET"), el(&[0x57, 0x41], b"SECRETapp"), el(&[0x44, 0x89], b"time")].concat());
        let tail = [el(&[0x1F, 0x43, 0xB6, 0x75], &el(&[0xA3], b"frame")), el(&[0x12, 0x54, 0xC3, 0x67], b"SECRET tag")].concat();
        let w = [&el(&[0x1A, 0x45, 0xDF, 0xA3], b"webm")[..], &[0x18, 0x53, 0x80, 0x67, 0x01, 255, 255, 255, 255, 255, 255, 255], &info, &tail].concat();
        let (_, out) = clean("a.webm", &w).unwrap();
        assert!(out.len() == w.len() && !has(&out, b"SECRET") && has(&out, b"time") && has(&out, b"frame"));
        assert_eq!(webm(&out).unwrap(), out, "still walks from end to end");

        // Opus: comments split over two pages
        let page = |segs: &[u8], v: &[u8]| [&b"OggS\0\0\0\0\0\0\0\0\0\0abcd\0\0\0\0CRC!"[..], &[segs.len() as u8], segs, v].concat();
        let tags = [&b"OpusTags\x06\0\0\0SECRET\x01\0\0\0"[..], &[b'x'; 251], b"SECRET"].concat();
        let o = [page(&[4], b"head"), page(&[255], &tags[..255]), page(&[(tags.len() - 255) as u8, 5], &[&tags[255..], b"sound"].concat())].concat();
        let (_, out) = clean("a.opus", &o).unwrap();
        assert!(out.len() == o.len() && !has(&out, b"SECRET") && has(&out, b"sound") && !has(&out, b"CRC!"));

        let wav = [&b"RIFF\0\0\0\0WAVEfmt \x02\0\0\0ab"[..], b"LIST\x06\0\0\0SECRET", b"data\x04\0\0\0tone"].concat();
        let (name, out) = clean("voice_1.wav", &wav).unwrap();
        assert!(name.starts_with("voice_") && !has(&out, b"SECRET") && out.ends_with(b"tone"));

        let f = b"fLaC\0\0\0\x02in\x03\0\0\x02sk\x84\0\0\x06SECRETsound";
        assert_eq!(clean("a.flac", f).unwrap().1, b"fLaC\0\0\0\x02in\x83\0\0\x02sksound");

        let mut z = zip::ZipWriter::new(Cursor::new(vec![]));
        for (n, v) in [("[Content_Types].xml", &b"<Types/>"[..]), ("docProps/core.xml", b"SECRET"), ("word/document.xml", b"hello"), ("word/media/1.jpg", &j)] {
            z.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(v).unwrap();
        }
        let (name, out) = clean("plan.docx", &z.finish().unwrap().into_inner()).unwrap();
        assert_eq!(name, "plan.docx");
        let mut z = zip::ZipArchive::new(Cursor::new(out)).unwrap();
        let mut all = vec![];
        (0..z.len()).for_each(|i| drop(z.by_index(i).unwrap().read_to_end(&mut all)));
        assert!(z.len() == 4 && has(&all, b"hello") && !has(&all, b"SECRET"));

        let mut doc = lopdf::Document::with_version("1.5");
        let pages = doc.add_object(lopdf::dictionary! { "Type" => "Pages", "Kids" => vec![], "Count" => 0 });
        let root = doc.add_object(lopdf::dictionary! { "Type" => "Catalog", "Pages" => pages });
        let who = doc.add_object(lopdf::dictionary! { "Author" => lopdf::Object::string_literal("SECRET") });
        doc.trailer.set("Root", root);
        doc.trailer.set("Info", who);
        let mut bytes = vec![];
        doc.save_to(&mut bytes).unwrap();
        assert!(has(&bytes, b"SECRET"));
        let (_, out) = clean("plan.pdf", &bytes).unwrap();
        assert!(!has(&out, b"SECRET") && lopdf::Document::load_mem(&out).is_ok());

        let (_, out) = clean("a.mp3", b"ID3\x04\0\0\0\0\0\x06SECRET\xFF\xFBsound").unwrap();
        assert_eq!(out, b"\xFF\xFBsound");
    }

    #[test]
    fn junk_never_panics() {
        for head in [&b"\xFF\xD8\xFF\xE1"[..], b"\x89PNG\r\n\x1a\n", b"GIF89a", b"RIFF\0\0\0\0WEBP", b"RIFF\0\0\0\0WAVE", b"\0\0\0\x08ftypisom", b"\0\0\0\x0Cftypheic\0\0\x01\0meta", b"\x1A\x45\xDF\xA3", b"OggS", b"fLaC", b"PK\x03\x04", b"%PDF-1.5\n", b"ID3"] {
            for n in 0..300 {
                let mut d = head.to_vec();
                d.extend(crate::store::random::<300>()[..n].iter());
                let _ = clean("x.mp3", &d);
            }
        }
        assert!(clean("notes.txt", b"hello").is_none());
    }
}
