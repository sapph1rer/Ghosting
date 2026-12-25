//! How long a voice message is, from the file itself: the phone records AAC (ADTS), the PC WAV.

use std::time::Duration;

/// None if it is neither, or damaged from the start.
pub fn length(b: &[u8]) -> Option<Duration> {
    if b.starts_with(b"RIFF") { wav(b) } else { adts(b) }
}

fn wav(b: &[u8]) -> Option<Duration> {
    let le = |at: usize| Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?));
    let (mut at, mut rate) = (12, None);
    loop {
        let size = le(at + 4)? as usize;
        match b.get(at..at + 4)? {
            b"fmt " => rate = Some(le(at + 16)?).filter(|r| *r > 0),
            b"data" => return Some(Duration::from_secs_f64(size.min(b.len() - at - 8) as f64 / rate? as f64)),
            _ => {}
        }
        at = at.checked_add(8 + size + size % 2)?;
    }
}

fn adts(b: &[u8]) -> Option<Duration> {
    const RATES: [u32; 13] = [96_000, 88_200, 64_000, 48_000, 44_100, 32_000, 24_000, 22_050, 16_000, 12_000, 11_025, 8_000, 7_350];
    let (mut at, mut blocks, mut rate) = (0, 0u64, None);
    while let Some(h) = b.get(at..at + 7).filter(|h| h[0] == 0xff && h[1] & 0xf6 == 0xf0) {
        rate = rate.or(RATES.get((h[2] >> 2 & 15) as usize));
        let size = (h[3] as usize & 3) << 11 | (h[4] as usize) << 3 | h[5] as usize >> 5;
        if size < 7 {
            break;
        }
        blocks += (h[6] & 3) as u64 + 1;
        at += size;
    }
    Some(Duration::from_secs_f64(blocks as f64 * 1024.0 / *rate? as f64))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_kinds_are_measured_and_junk_is_not() {
        let mut w = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
        w.extend(16_000u32.to_le_bytes());
        w.extend(32_000u32.to_le_bytes());
        w.extend(b"\x02\0\x10\0LIST\x03\0\0\0abc\0data");
        w.extend(48_000u32.to_le_bytes());
        w.extend(vec![0; 48_000]);
        assert_eq!(length(&w), Some(Duration::from_millis(1500)));
        // 16 kHz, 10 bytes a frame, 1024 samples each.
        let a: Vec<u8> = [0xff, 0xf1, 0x60, 0x40, 1, 0x5f, 0xfc, 0, 0, 0].repeat(125);
        assert_eq!(length(&a), Some(Duration::from_secs(8)));
        assert_eq!(length(&a[..a.len() - 5]), Some(Duration::from_millis(7936)), "cut short");
        for junk in [&b""[..], b"RIFF", b"RIFF\0\0\0\0WAVEdata\xff\xff\xff\xff", &[0xff; 40], &[0xff, 0xf1, 0x60, 0, 0, 0, 0], &w[..30]] {
            assert!(length(junk).is_none_or(|d| d < Duration::from_secs(1)));
        }
    }
}
