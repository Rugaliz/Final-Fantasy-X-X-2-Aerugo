//! VP8 decoding (the `vp8-decoder` crate, part of the program: nothing has to be installed). Its pictures are the
//! same as libvpx's, byte for byte (compared on nineteen of the games' movies).

use vp8_decoder::{DecodeError, Decoder};

/// One decoded picture in I420 (planar YUV 4:2:0); the players draw the planes through the game's shaders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub y: Vec<u8>,
    pub u: Vec<u8>,
    pub v: Vec<u8>,
}

/// A VP8 decoder.
pub struct Vp8Decoder(Decoder);

impl std::fmt::Debug for Vp8Decoder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Vp8Decoder").finish_non_exhaustive()
    }
}

impl Default for Vp8Decoder {
    fn default() -> Vp8Decoder {
        Vp8Decoder(Decoder::new())
    }
}

impl Vp8Decoder {
    /// Decode one compressed frame; returns the picture, if it is one to show.
    pub fn decode(&mut self, data: &[u8]) -> Result<Option<Picture>, DecodeError> {
        let Some(p) = self.0.decode(data)? else { return Ok(None) };
        let plane = |from: &[u8], stride: usize, width: u32, height: u32| -> Vec<u8> {
            let width = width as usize;
            let mut out = Vec::with_capacity(width * height as usize);
            for row in from.chunks(stride).take(height as usize) {
                out.extend_from_slice(&row[..width]);
            }
            out
        };
        let (cw, ch) = (p.chroma_width(), p.chroma_height());
        Ok(Some(Picture {
            width: p.width,
            height: p.height,
            y: plane(p.y, p.y_stride, p.width, p.height),
            u: plane(p.u, p.uv_stride, cw, ch),
            v: plane(p.v, p.uv_stride, cw, ch),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn garbage_fails_cleanly() {
        let mut d = Vp8Decoder::default();
        assert!(d.decode(&[0, 0, 0]).is_err());
        assert!(d.decode(&[]).is_err());
    }
}
