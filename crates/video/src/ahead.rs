//! A movie read and decoded on a thread of its own, a few pictures ahead of the one shown: the frame that shows a picture
//! does not wait for its decoding, nor for the file.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;

use crate::{Movie, MovieError, Picture, Source};

/// The pictures kept ready (a third of a second at 30 a second; one of 1280x720 has 1.4 MB).
const READY: usize = 10;

#[derive(Default)]
struct State {
    pictures: VecDeque<(i64, Picture)>,
    audio: Vec<f32>,
    /// A picture later than this is asked for.
    wanted: i64,
    /// What went wrong, until it is told.
    errors: VecDeque<MovieError>,
    /// Nothing more comes.
    ended: bool,
    stop: bool,
}

impl State {
    fn has_wanted(&self) -> bool {
        self.pictures.back().is_some_and(|(t, _)| *t > self.wanted)
    }
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    /// The thread has something to do.
    work: Condvar,
    /// The thread has done something.
    done: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A [`Movie`] decoded ahead.
pub struct MovieAhead {
    pub width: u32,
    pub height: u32,
    pub audio_rate: u32,
    pub audio_channels: u16,
    pub duration_s: f64,
    has_audio: bool,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for MovieAhead {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MovieAhead")
            .field("width", &self.width)
            .field("height", &self.height)
            .finish_non_exhaustive()
    }
}

impl MovieAhead {
    pub fn open<S: Source + Send + 'static>(source: S) -> Result<MovieAhead, MovieError> {
        let movie = Movie::open(source)?;
        let shared = Arc::new(Shared::default());
        shared.lock().wanted = -1;
        let mut ahead = MovieAhead {
            width: movie.width,
            height: movie.height,
            audio_rate: movie.audio_rate,
            audio_channels: movie.audio_channels,
            duration_s: movie.duration_s,
            has_audio: movie.has_audio(),
            shared: shared.clone(),
            thread: None,
        };
        let thread = std::thread::Builder::new().name("movie".into()).spawn(move || {
            let end = End(shared);
            decode(movie, &end.0);
        });
        ahead.thread = Some(thread.map_err(MovieError::Thread)?);
        Ok(ahead)
    }

    pub fn has_audio(&self) -> bool {
        self.has_audio
    }

    /// Whether every picture was given out and no more comes.
    pub fn ended(&self) -> bool {
        let s = self.shared.lock();
        s.ended && s.pictures.is_empty()
    }

    /// Wait until a picture later than `time_ns` is ready (or the movie ends): at once, when the thread is ahead.
    pub fn fill(&mut self, time_ns: i64) -> Result<(), MovieError> {
        let mut s = self.shared.lock();
        s.wanted = time_ns;
        self.shared.work.notify_one();
        while !s.has_wanted() && !s.ended && s.errors.is_empty() {
            s = self.shared.done.wait(s).unwrap_or_else(PoisonError::into_inner);
        }
        s.errors.pop_front().map_or(Ok(()), Err)
    }

    /// The latest picture at or before `time_ns`, dropping older ones.
    pub fn picture_at(&mut self, time_ns: i64) -> Option<Picture> {
        let mut s = self.shared.lock();
        let mut latest = None;
        while s.pictures.front().is_some_and(|(t, _)| *t <= time_ns) {
            latest = s.pictures.pop_front().map(|(_, p)| p);
        }
        if latest.is_some() {
            self.shared.work.notify_one();
        }
        latest
    }

    /// Interleaved audio decoded since the last call.
    pub fn take_audio(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.shared.lock().audio)
    }
}

impl Drop for MovieAhead {
    fn drop(&mut self) {
        self.shared.lock().stop = true;
        self.shared.work.notify_one();
        if let Some(t) = self.thread.take() {
            // (A fault in the thread was reported where it happened; the movie is over either way.)
            let _ = t.join();
        }
    }
}

/// However the thread ends, nobody waits for it any longer.
struct End(Arc<Shared>);

impl Drop for End {
    fn drop(&mut self) {
        self.0.lock().ended = true;
        self.0.done.notify_all();
    }
}

fn decode<S: Source>(mut movie: Movie<S>, shared: &Shared) {
    loop {
        {
            let mut s = shared.lock();
            while !s.stop && s.pictures.len() >= READY && s.has_wanted() {
                s = shared.work.wait(s).unwrap_or_else(PoisonError::into_inner);
            }
            if s.stop {
                return;
            }
        }
        let step = movie.step();
        let mut s = shared.lock();
        match step {
            Ok(true) => {
                s.pictures.extend(movie.take_pictures());
                s.audio.append(&mut movie.take_audio());
            }
            Ok(false) => return,
            Err(e) => {
                // A picture or a piece of sound that does not decode is left out; a file that does not read ends the movie.
                let over = matches!(e, MovieError::Webm(_));
                s.errors.push_back(e);
                if over {
                    return;
                }
            }
        }
        shared.done.notify_all();
    }
}
