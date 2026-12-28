//! The texture video's pictures (PhyreScene's decoder thread and its upload, render callback 672070 →
//! a284a0): the movie decoded at the clock the game keeps, each picture's Y, U and V planes copied into three
//! single-channel textures (Y full size, U and V half), which the screens' shader (VfxTextureVideo.fx) samples
//! as TextureSamplerY, TextureSamplerU and TextureSamplerV.

use std::sync::Arc;

use aerugo_gfx::{Renderer, TexFormat, TextureDesc, TextureHandle};
use aerugo_vfs::Vfs;
use aerugo_video::{Chunked, MovieAhead};

type MemorySource = Chunked<Box<dyn FnMut(u64, usize) -> Result<Vec<u8>, String> + Send>>;

struct Open {
    path: String,
    movie: MovieAhead,
    file: Arc<Vec<u8>>,
    duration_ns: i64,
    /// The clock of the last picture asked for (a smaller one: the loop went round).
    last_ns: i64,
    planes: Option<([TextureHandle; 3], (u32, u32))>,
}

#[derive(Default)]
pub struct TextureVideoPlayer {
    open: Option<Open>,
    /// A movie that did not open (reported once).
    failed: Option<String>,
}

impl std::fmt::Debug for TextureVideoPlayer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TextureVideoPlayer").field("path", &self.open.as_ref().map(|o| &o.path)).finish()
    }
}

fn movie_of(file: &Arc<Vec<u8>>) -> Result<MovieAhead, String> {
    let data = file.clone();
    let read: Box<dyn FnMut(u64, usize) -> Result<Vec<u8>, String> + Send> = Box::new(move |at, n| {
        let at = at as usize;
        Ok(data.get(at..(at + n).min(data.len())).unwrap_or_default().to_vec())
    });
    MovieAhead::open(Chunked::new(file.len() as u64, 4 << 20, read)).map_err(|e| e.to_string())
}

impl TextureVideoPlayer {
    fn close(&mut self, renderer: &mut Renderer) {
        if let Some(o) = self.open.take()
            && let Some((planes, _)) = o.planes
        {
            for p in planes {
                renderer.destroy_texture(p);
            }
        }
    }

    /// The planes for the frame (`shown`: the movie and its clock; none: nothing drawn). The planes keep the
    /// last picture in until a later one is decoded.
    pub fn frame(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        shown: Option<&aerugo_sim::field::texture_video::Shown>,
    ) -> Option<[TextureHandle; 3]> {
        let shown = shown?;
        if self.open.as_ref().is_none_or(|o| o.path != shown.path) {
            self.close(renderer);
            if self.failed.as_deref() == Some(shown.path.as_str()) {
                return None;
            }
            let opened = vfs.read(&shown.path).map_err(|e| e.to_string()).and_then(|d| {
                let file = Arc::new(d);
                let movie = movie_of(&file)?;
                let duration_ns = (movie.duration_s * 1e9) as i64;
                Ok(Open { path: shown.path.clone(), movie, file, duration_ns, last_ns: 0, planes: None })
            });
            match opened {
                Ok(o) => self.open = Some(o),
                Err(e) => {
                    log::error!("the texture video {}: {e}", shown.path);
                    self.failed = Some(shown.path.clone());
                    return None;
                }
            }
        }
        let o = self.open.as_mut()?;
        let mut t = (shown.seconds * 1e9) as i64;
        if shown.looping && o.duration_ns > 0 {
            t %= o.duration_ns;
        }
        if t < o.last_ns {
            // (Round the loop: the decoder starts the file again.)
            match movie_of(&o.file) {
                Ok(m) => o.movie = m,
                Err(e) => log::error!("the texture video {}: {e}", o.path),
            }
        }
        o.last_ns = t;
        if let Err(e) = o.movie.fill(t) {
            log::error!("the texture video {}: {e}", o.path);
        }
        if let Some(picture) = o.movie.picture_at(t) {
            let size = (picture.width, picture.height);
            let half = (picture.width.div_ceil(2), picture.height.div_ceil(2));
            // (The textures follow the video's size: a284a0 resizes them when it changes.)
            if o.planes.as_ref().is_none_or(|(_, s)| *s != size) {
                if let Some((old, _)) = o.planes.take() {
                    for p in old {
                        renderer.destroy_texture(p);
                    }
                }
                let make = |renderer: &mut Renderer, (w, h): (u32, u32), data: &[u8], name: &str| {
                    renderer
                        .create_texture(&TextureDesc {
                            format: TexFormat::R8,
                            width: w,
                            height: h,
                            levels: 1,
                            layers: 1,
                            cube: false,
                            data: vec![data],
                            name,
                        })
                        .map_err(|e| log::error!("the texture video's {name}: {e:#}"))
                        .ok()
                };
                let y = make(renderer, size, &picture.y, "texture video Y");
                let u = make(renderer, half, &picture.u, "texture video U");
                let v = make(renderer, half, &picture.v, "texture video V");
                if let (Some(y), Some(u), Some(v)) = (y, u, v) {
                    o.planes = Some(([y, u, v], size));
                }
            } else if let Some(([y, u, v], _)) = o.planes {
                for (handle, data) in [(y, &picture.y), (u, &picture.u), (v, &picture.v)] {
                    if let Err(e) = renderer.update_texture(handle, data) {
                        log::error!("the texture video's planes: {e:#}");
                    }
                }
            }
        }
        o.planes.as_ref().map(|(p, _)| *p)
    }
}
