//! Pictures for the game's textures: PNG and DDS files, of any size.

use super::cluster::ClusterWriter;
use crate::phyre::Cluster;
use crate::texture::{PixelFormat, read_textures};

/// Longest side a picture may have.
const LARGEST: u32 = 16384;

/// A picture with its smaller levels, each half the size of the one before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub format: PixelFormat,
    pub width: u32,
    pub height: u32,
    pub levels: Vec<Vec<u8>>,
}

impl Picture {
    /// Read a file by its ending.
    pub fn read(name: &str, data: &[u8]) -> Result<Picture, String> {
        let picture = if name.ends_with(".dds") { read_dds(data) } else { read_png(data) }?;
        if picture.width == 0 || picture.height == 0 || picture.width.max(picture.height) > LARGEST {
            return Err(format!("a picture of {} × {}", picture.width, picture.height));
        }
        Ok(picture)
    }

    /// The smaller levels made, unless it has some, or cannot be drawn from (block formats).
    pub fn with_levels(mut self, wanted: bool) -> Picture {
        if wanted && self.levels.len() == 1 && self.format == PixelFormat::Rgba8 {
            let (mut w, mut h) = (self.width as usize, self.height as usize);
            while w > 1 || h > 1 {
                let half = halved(&self.levels[self.levels.len() - 1], w, h);
                (w, h) = ((w / 2).max(1), (h / 2).max(1));
                self.levels.push(half);
            }
        }
        self
    }
}

/// RGBA pixels at half the size: each the mean of four, by how much they are seen.
fn halved(px: &[u8], w: usize, h: usize) -> Vec<u8> {
    let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
    let mut out = Vec::with_capacity(nw * nh * 4);
    for y in 0..nh {
        for x in 0..nw {
            let mut sum = [0u32; 4];
            let mut plain = [0u32; 3];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let at = ((2 * y + dy).min(h - 1) * w + (2 * x + dx).min(w - 1)) * 4;
                let p = &px[at..at + 4];
                let a = u32::from(p[3]);
                for k in 0..3 {
                    sum[k] += u32::from(p[k]) * a;
                    plain[k] += u32::from(p[k]);
                }
                sum[3] += a;
            }
            for k in 0..3 {
                let c = (sum[k] + sum[3] / 2).checked_div(sum[3]).unwrap_or((plain[k] + 2) / 4);
                out.push(c as u8);
            }
            out.push(((sum[3] + 2) / 4) as u8);
        }
    }
    out
}

fn read_png(data: &[u8]) -> Result<Picture, String> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(data));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let mut px = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut px).map_err(|e| e.to_string())?;
    px.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => px,
        png::ColorType::Rgb => px.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        png::ColorType::Grayscale => px.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::GrayscaleAlpha => px.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
        png::ColorType::Indexed => return Err("a palette that did not expand".into()),
    };
    Ok(Picture { format: PixelFormat::Rgba8, width: info.width, height: info.height, levels: vec![rgba] })
}

/// A DDS file: BC1, BC2, BC3 and BC7 blocks, and 32 bit colours, with the levels it has.
fn read_dds(d: &[u8]) -> Result<Picture, String> {
    let word = |k: usize| d.get(4 * k..4 * k + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if d.get(..4) != Some(b"DDS ") || d.len() < 128 {
        return Err("no DDS file".into());
    }
    let word = |k| word(k).unwrap_or(0);
    let (height, width, count, flags) = (word(3), word(4), word(7).max(1), word(20));
    const FOURCC: u32 = 4;
    const RGB: u32 = 0x40;
    let mut at = 128;
    let format = if flags & FOURCC != 0 {
        match &d[84..88] {
            b"DXT1" => PixelFormat::Bc1,
            b"DXT3" => PixelFormat::Bc2,
            b"DXT5" => PixelFormat::Bc3,
            b"DX10" => {
                at = 148;
                // (DXGI_FORMAT, in its plain and its sRGB form.)
                match word(32) {
                    28 | 29 => PixelFormat::Rgba8,
                    87 | 91 => PixelFormat::Bgra8,
                    71 | 72 => PixelFormat::Bc1,
                    74 | 75 => PixelFormat::Bc2,
                    77 | 78 => PixelFormat::Bc3,
                    98 | 99 => PixelFormat::Bc7,
                    n => return Err(format!("a DDS file of DXGI format {n}: use BC1, BC2, BC3 or BC7")),
                }
            }
            other => {
                let name = String::from_utf8_lossy(other).into_owned();
                return Err(format!("a DDS file of format {name}: use BC1, BC2, BC3 or BC7"));
            }
        }
    } else if flags & RGB != 0 && word(22) == 32 {
        match word(23) {
            0xff => PixelFormat::Rgba8,
            0xff_0000 => PixelFormat::Bgra8,
            _ => return Err("a DDS file with an unusual order of colours".into()),
        }
    } else {
        return Err("a DDS file neither of blocks nor of 32 bit colours".into());
    };
    if word(28) & 0x200 != 0 {
        return Err("a DDS file of a cube".into());
    }
    let mut levels = Vec::new();
    for l in 0..count.min(15) {
        let size = format.level_size(width.checked_shr(l).unwrap_or(0), height.checked_shr(l).unwrap_or(0));
        let Some(level) = d.get(at..at + size) else { break };
        levels.push(level.to_vec());
        at += size;
        if width >> l <= 1 && height >> l <= 1 {
            break;
        }
    }
    if levels.is_empty() {
        return Err("a DDS file that ends early".into());
    }
    Ok(Picture { format, width, height, levels })
}

/// Whether a texture has smaller levels.
pub fn has_levels(cluster: &Cluster) -> bool {
    matches!(read_textures(cluster).first(), Some(Ok(t)) if t.levels.len() > t.faces as usize)
}

/// The texture's cluster with another picture in it.
pub fn into_cluster(cluster: &Cluster, picture: &Picture) -> Result<Vec<u8>, String> {
    let [texture] = cluster.objects("PTexture2D")[..] else { return Err("not one flat texture".into()) };
    let mut w = ClusterWriter::new(cluster);
    w.set(texture, "m_width", picture.width)?;
    w.set(texture, "m_height", picture.height)?;
    let below = picture.levels.len() as u32 - 1;
    w.set(texture, "m_maxMipLevel", below)?;
    w.set(texture, "m_mipmapCount", below)?;
    w.set_string(texture, "m_format", picture.format.name())?;
    w.texture = picture.levels.concat();
    Ok(w.finish())
}

/// RGBA pixels as a PNG file.
pub fn png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, width, height);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    let mut w = e.write_header().map_err(|e| e.to_string())?;
    w.write_image_data(rgba).map_err(|e| e.to_string())?;
    w.finish().map_err(|e| e.to_string())?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dds(fourcc: &[u8; 4], w: u32, h: u32, levels: u32, extra: &[u8], data: usize) -> Vec<u8> {
        let mut d = vec![0u8; 128];
        d[..4].copy_from_slice(b"DDS ");
        for (k, v) in [(3, h), (4, w), (7, levels), (20, 4)] {
            d[4 * k..4 * k + 4].copy_from_slice(&v.to_le_bytes());
        }
        d[84..88].copy_from_slice(fourcc);
        d.extend_from_slice(extra);
        d.resize(d.len() + data, 7);
        d
    }

    #[test]
    fn dds_files() {
        let p = Picture::read("a.dds", &dds(b"DXT5", 8, 4, 4, &[], 32 + 16 * 3)).unwrap();
        assert_eq!((p.format, p.width, p.height), (PixelFormat::Bc3, 8, 4));
        assert_eq!(p.levels.iter().map(Vec::len).collect::<Vec<_>>(), [32, 16, 16, 16]);
        let ten = [98u32, 3, 0, 1, 0].map(u32::to_le_bytes).concat();
        let p = Picture::read("a.dds", &dds(b"DX10", 4, 4, 0, &ten, 16)).unwrap();
        assert_eq!((p.format, p.levels.len()), (PixelFormat::Bc7, 1));
        // Cut short: the levels that are there; none: an error, as for what is no DDS file.
        assert_eq!(Picture::read("a.dds", &dds(b"DXT1", 8, 8, 4, &[], 40)).unwrap().levels.len(), 2);
        assert!(Picture::read("a.dds", &dds(b"DXT1", 8, 8, 1, &[], 4)).is_err());
        assert!(Picture::read("a.dds", b"DDS").is_err());
        assert!(Picture::read("a.dds", &dds(b"ATI2", 8, 8, 1, &[], 64)).is_err());
    }

    #[test]
    fn png_files_and_their_levels() {
        let px: Vec<u8> = [[200, 0, 0, 255], [0, 0, 0, 0], [100, 0, 0, 255], [0, 0, 0, 0]].concat();
        let p = Picture::read("a.png", &png(2, 2, &px).unwrap()).unwrap();
        assert_eq!((p.width, p.height, &p.levels), (2, 2, &vec![px]));
        // What is not seen does not darken what is.
        let p = p.with_levels(true);
        assert_eq!(p.levels[1], [150, 0, 0, 128]);
        assert_eq!(p.levels.len(), 2);
        assert!(Picture::read("a.png", b"no picture").is_err());
    }
}
