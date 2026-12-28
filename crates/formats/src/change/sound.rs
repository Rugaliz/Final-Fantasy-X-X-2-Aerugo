//! Sounds for the samples of the game's banks: WAV and OGG (Vorbis) files, at any rate, in mono or stereo.

use std::io::Cursor;

use lewton::inside_ogg::OggStreamReader;

/// What a sound file is, without its samples.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Info {
    pub rate: u32,
    pub channels: u16,
    pub frames: u32,
    /// The frames it goes back to and loops from (the last one belongs to the loop): a WAV file's `smpl` chunk, or an OGG
    /// file's comments LOOPSTART with LOOPLENGTH or LOOPEND.
    pub looping: Option<(u32, u32)>,
}

const READ_AT_ONCE: u64 = 1 << 16;

/// What the file is; `part` reads a part of it (start, length), of its `len` bytes.
pub fn info(
    name: &str,
    len: u64,
    part: &dyn Fn(u64, u64) -> std::io::Result<Vec<u8>>,
) -> Result<Info, String> {
    let read = |at: u64, n: u64| part(at, n).map_err(|e| e.to_string());
    if name.ends_with(".wav") {
        return Ok(wav_layout(len, &read)?.0);
    }
    let open = |head: Vec<u8>| OggStreamReader::new(Cursor::new(head)).map_err(|e| e.to_string());
    let ogg = match open(read(0, READ_AT_ONCE)?) {
        Ok(o) => o,
        // (Pictures among the comments make for long ones.)
        Err(_) => open(read(0, len)?)?,
    };
    // The last page says how many frames there are up to its end.
    let tail = read(len.saturating_sub(READ_AT_ONCE), READ_AT_ONCE)?;
    let page = tail.windows(4).rposition(|w| w == b"OggS").ok_or("an OGG file without an end")?;
    let frames = tail.get(page + 6..page + 14).ok_or("an OGG file cut short")?;
    let frames = u64::from_le_bytes(frames.try_into().map_err(|_| "cut short")?);
    let comment = |key: &str| -> Option<u32> {
        let all = &ogg.comment_hdr.comment_list;
        all.iter().find(|(k, _)| k.eq_ignore_ascii_case(key))?.1.trim().parse().ok()
    };
    let looping = comment("LOOPSTART").and_then(|start| {
        let end = comment("LOOPLENGTH").map(|n| start.saturating_add(n)).or_else(|| comment("LOOPEND"))?;
        (start < end).then(|| (start, end - 1))
    });
    let (rate, channels) = (ogg.ident_hdr.audio_sample_rate, u16::from(ogg.ident_hdr.audio_channels));
    checked(Info { rate, channels, frames: u32::try_from(frames).map_err(|_| "too long")?, looping })
}

fn checked(mut i: Info) -> Result<Info, String> {
    if !(1..=8).contains(&i.channels) || !(1000..=192_000).contains(&i.rate) || i.frames == 0 {
        return Err(format!("{} channels, {} Hz, {} frames", i.channels, i.rate, i.frames));
    }
    i.looping = i.looping.map(|(a, b)| (a, b.min(i.frames - 1))).filter(|(a, b)| a < b);
    Ok(i)
}

/// How a WAV file's samples are kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kept {
    Int(usize),
    Float,
}

/// What a WAV file is, how its samples are kept and where they lie.
fn wav_layout(
    len: u64,
    read: &dyn Fn(u64, u64) -> Result<Vec<u8>, String>,
) -> Result<(Info, Kept, std::ops::Range<u64>), String> {
    let head = read(0, 12)?;
    if head.get(..4) != Some(b"RIFF") || head.get(8..12) != Some(b"WAVE") {
        return Err("no WAV file".into());
    }
    let u16_at = |d: &[u8], at: usize| d.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let u32_at =
        |d: &[u8], at: usize| d.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let (mut at, mut format, mut data, mut looping) = (12, None, None, None);
    while at + 8 <= len {
        let h = read(at, 8)?;
        let Some(size) = u32_at(&h, 4).map(u64::from) else { break };
        at += 8;
        match &h[..4] {
            b"fmt " => {
                let f = read(at, size.min(40))?;
                let (Some(mut tag), Some(channels), Some(rate), Some(bits)) =
                    (u16_at(&f, 0), u16_at(&f, 2), u32_at(&f, 4), u16_at(&f, 14))
                else {
                    return Err("a WAV file cut short".into());
                };
                if tag == 0xfffe {
                    tag = u16_at(&f, 24).unwrap_or(tag);
                }
                let kept = match (tag, bits) {
                    (1, 8 | 16 | 24 | 32) => Kept::Int(usize::from(bits / 8)),
                    (3, 32) => Kept::Float,
                    _ => return Err(format!("a WAV file of kind {tag} with {bits} bits: use plain PCM")),
                };
                format = Some((channels, rate, kept));
            }
            b"data" => data = Some(at..(at + size).min(len)),
            b"smpl" => {
                let s = read(at, size.min(60))?;
                if u32_at(&s, 28).is_some_and(|n| n > 0) {
                    looping = u32_at(&s, 44).zip(u32_at(&s, 48));
                }
            }
            _ => {}
        }
        at += size + size % 2;
    }
    let ((channels, rate, kept), data) = format.zip(data).ok_or("a WAV file without its sound")?;
    let bytes = if let Kept::Int(n) = kept { n } else { 4 };
    let frames = (data.end - data.start) / (bytes * usize::from(channels.max(1))) as u64;
    let frames = u32::try_from(frames).map_err(|_| "too long")?;
    Ok((checked(Info { rate, channels, frames, looping })?, kept, data))
}

/// The file's samples, the channels' side by side.
pub fn samples(name: &str, d: &[u8]) -> Result<Vec<i16>, String> {
    if name.ends_with(".wav") {
        let read = |at: u64, n: u64| {
            let a = (at as usize).min(d.len());
            Ok(d[a..(a + n as usize).min(d.len())].to_vec())
        };
        let (_, kept, data) = wav_layout(d.len() as u64, &read)?;
        let d = &d[data.start as usize..data.end as usize];
        return Ok(match kept {
            Kept::Int(1) => d.iter().map(|&b| (i16::from(b) - 128) << 8).collect(),
            // (Of a longer one, the two bytes that weigh most.)
            Kept::Int(n) => d.chunks_exact(n).map(|b| i16::from_le_bytes([b[n - 2], b[n - 1]])).collect(),
            Kept::Float => d
                .chunks_exact(4)
                .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                .map(|v| (v * 32768.0).round().clamp(-32768.0, 32767.0) as i16)
                .collect(),
        });
    }
    let mut ogg = OggStreamReader::new(Cursor::new(d)).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    while let Some(packet) = ogg.read_dec_packet_itl().map_err(|e| e.to_string())? {
        out.extend_from_slice(&packet);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(tag: u16, bits: u16, channels: u16, data: &[u8], smpl: Option<(u32, u32)>) -> Vec<u8> {
        let mut w = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0".to_vec();
        w.extend(tag.to_le_bytes());
        w.extend(channels.to_le_bytes());
        w.extend(22050u32.to_le_bytes());
        w.extend([0; 6]);
        w.extend(bits.to_le_bytes());
        if let Some((a, b)) = smpl {
            w.extend(b"smpl\x3c\0\0\0");
            let mut s = [0u32; 15];
            (s[7], s[11], s[12]) = (1, a, b);
            w.extend(s.iter().flat_map(|v| v.to_le_bytes()));
        }
        w.extend(b"data");
        w.extend((data.len() as u32).to_le_bytes());
        w.extend(data);
        w
    }

    fn read(d: &[u8]) -> (Info, Vec<i16>) {
        let part = |at: u64, n: u64| {
            let a = (at as usize).min(d.len());
            Ok(d[a..(a + n as usize).min(d.len())].to_vec())
        };
        (info("a.wav", d.len() as u64, &part).unwrap(), samples("a.wav", d).unwrap())
    }

    #[test]
    fn wav_files() {
        let (i, s) = read(&wav(1, 16, 2, &[1, 0, 2, 0, 3, 0, 4, 0], Some((0, 9))));
        assert_eq!(i, Info { rate: 22050, channels: 2, frames: 2, looping: Some((0, 1)) });
        assert_eq!(s, [1, 2, 3, 4]);
        assert_eq!(read(&wav(1, 8, 1, &[128, 0, 255], None)).1, [0, -32768, 127 << 8]);
        assert_eq!(read(&wav(1, 24, 1, &[9, 1, 0], None)).1, [1]);
        let floats: Vec<u8> = [0.5f32, -2.0].iter().flat_map(|v| v.to_le_bytes()).collect();
        assert_eq!(read(&wav(3, 32, 1, &floats, None)).1, [16384, -32768]);
        assert!(samples("a.wav", &wav(2, 4, 1, &[0; 8], None)).is_err());
        assert!(samples("a.wav", b"RIFF").is_err() && samples("a.ogg", b"no").is_err());
    }
}
