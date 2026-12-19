//! The game's steps apart from the screen: one step of an event as the game screen runs it, and a thread that
//! runs the steps by its own 30 Hz clock while the screen draws from the snapshots it publishes.
//!
//! The thread is asked for with `AERUGO_SIM_THREAD` on the game screen (never with a scripted or fast-forward
//! run: those run their steps in lockstep with their frames, so that a run repeats exactly).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use aerugo_sim::field::{Event, Input};
use aerugo_vfs::Vfs;

use crate::snapshot::FrameSnapshot;

/// One step of an event as the game screen runs it: the player's default body (the first party member with a
/// body, until the scripts say otherwise; a loaded save's place put on it once), the motion frames the event
/// asks for and a movie's length (read from the archive), then the event's step.
pub fn step_event(event: &mut Event, vfs: &Vfs, input: Input, restore_position: &mut Option<[f32; 3]>) {
    if event.state.player.is_none() && event.initialized() {
        event.state.player = event.state.actors.iter().position(|a| a.model.is_some_and(|m| m >> 12 == 0));
        if let (Some(p), Some(pos)) = (event.state.player, restore_position.take()) {
            event.state.actors[p].pos = pos;
        }
    }
    event.load_motion_frames(vfs);
    if let Some(path) = event.movie_needing_length().map(str::to_owned) {
        let ticks = crate::viewer::movies::movie_ticks(vfs, &path).unwrap_or(0);
        event.set_movie_frames(ticks);
    }
    event.step(input);
}

/// The buttons for the thread's next step: the stick, the walk modifier and the held word as they are now, and
/// the presses since its last step.
#[derive(Debug, Clone, Copy, Default)]
pub struct StepInput {
    pub stick: [f32; 2],
    pub walk: bool,
    pub held: u32,
    pub confirm: bool,
    pub cancel: bool,
    pub alt: bool,
    pub pad: u32,
    /// The right stick, and whether a pad with sticks is there.
    pub right_stick: [f32; 2],
    pub analog: bool,
    /// The clock's value for the random streams.
    pub clock: u32,
}

/// What the thread has published: its steps so far, when the last one ended, the snapshot before it (for the
/// blend) and its own.
#[derive(Debug, Default)]
pub struct Published {
    pub steps: u64,
    pub at: Option<Instant>,
    pub previous: Option<Arc<FrameSnapshot>>,
    pub snapshot: Option<Arc<FrameSnapshot>>,
}

#[derive(Debug, Default)]
struct Slot {
    event: Option<Arc<Mutex<Event>>>,
    restore_position: Option<[f32; 3]>,
}

#[derive(Debug)]
struct Shared {
    slot: Mutex<Slot>,
    input: Mutex<StepInput>,
    published: Mutex<Published>,
    running: AtomicBool,
    quit: AtomicBool,
    /// Aerugo's play-test speed: steps per period.
    speed: std::sync::atomic::AtomicU32,
}

/// The thread that runs an event's steps.
#[derive(Debug)]
pub struct Stepper {
    shared: Arc<Shared>,
    thread: Option<std::thread::JoinHandle<()>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The steps' period (30 a second) and how many the thread makes up for at most when it falls behind.
const PERIOD: Duration = Duration::from_nanos(1_000_000_000 / 30);
const MAX_CATCH_UP: u32 = 4;

impl Stepper {
    pub fn new(vfs: Arc<Vfs>) -> Stepper {
        let shared = Arc::new(Shared {
            slot: Mutex::new(Slot::default()),
            input: Mutex::new(StepInput::default()),
            published: Mutex::new(Published::default()),
            running: AtomicBool::new(false),
            quit: AtomicBool::new(false),
            speed: std::sync::atomic::AtomicU32::new(1),
        });
        let thread_shared = shared.clone();
        let thread = std::thread::Builder::new()
            .name("game steps".into())
            .spawn(move || run(&thread_shared, &vfs))
            .map_err(|e| log::error!("the step thread did not start: {e}"))
            .ok();
        Stepper { shared, thread }
    }

    /// Aerugo's play-test speed (steps every 1/30 s).
    pub fn set_speed(&self, n: u32) {
        self.shared.speed.store(n.max(1), Ordering::Release);
    }

    /// The event to step from now on (none: no event), with a loaded save's place for the player. (The lock
    /// waits for a step in flight to end.)
    pub fn set_event(&self, event: Option<Arc<Mutex<Event>>>, restore_position: Option<[f32; 3]>) {
        *lock(&self.shared.slot) = Slot { event, restore_position };
        let mut p = lock(&self.shared.published);
        p.previous = None;
        p.snapshot = None;
        p.at = None;
    }

    /// Whether `event` is the one the thread steps.
    pub fn has_event(&self, event: &Arc<Mutex<Event>>) -> bool {
        lock(&self.shared.slot).event.as_ref().is_some_and(|e| Arc::ptr_eq(e, event))
    }

    /// The steps' period.
    pub fn period() -> Duration {
        PERIOD
    }

    /// Let the steps run, or hold them (a pause, a menu of the host's).
    pub fn set_running(&self, running: bool) {
        self.shared.running.store(running, Ordering::Release);
    }

    /// The buttons as they are now; the presses add to those the thread has not taken yet.
    pub fn push_input(&self, now: StepInput) {
        let mut i = lock(&self.shared.input);
        i.stick = now.stick;
        i.walk = now.walk;
        i.held = now.held;
        i.clock = now.clock;
        i.confirm |= now.confirm;
        i.cancel |= now.cancel;
        i.alt |= now.alt;
        i.pad |= now.pad;
    }

    /// What the thread has published.
    pub fn published(&self) -> std::sync::MutexGuard<'_, Published> {
        lock(&self.shared.published)
    }
}

impl Drop for Stepper {
    fn drop(&mut self) {
        self.shared.quit.store(true, Ordering::Release);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn run(shared: &Shared, vfs: &Vfs) {
    let mut next = Instant::now() + PERIOD;
    let mut last_stick = [0.0f32; 2];
    while !shared.quit.load(Ordering::Acquire) {
        let now = Instant::now();
        if now < next {
            std::thread::sleep((next - now).min(Duration::from_millis(2)));
            continue;
        }
        // Too far behind (a load, a debugger): the backlog is dropped, as the frame clock drops it.
        if now > next + PERIOD * MAX_CATCH_UP {
            next = now;
        }
        next += PERIOD / shared.speed.load(Ordering::Acquire).max(1);
        if !shared.running.load(Ordering::Acquire) {
            continue;
        }
        // (The slot stays locked for the step: the host's change of event waits for it to end.)
        let mut slot = lock(&shared.slot);
        let Some(event) = slot.event.clone() else { continue };
        let mut event = lock(&event);
        // A map change is pending: the host opens the next event; this one takes no more steps.
        if event.state.jump.is_some() {
            continue;
        }
        let taken = std::mem::take(&mut *lock(&shared.input));
        {
            // (The stick, the walk modifier and the held word stay as they are until the host says otherwise.)
            let mut i = lock(&shared.input);
            i.stick = taken.stick;
            i.walk = taken.walk;
            i.held = taken.held;
            i.right_stick = taken.right_stick;
            i.analog = taken.analog;
        }
        let stick_pressed = taken.stick != [0.0, 0.0] && last_stick == [0.0, 0.0];
        last_stick = taken.stick;
        let input = Input {
            stick: taken.stick,
            confirm: taken.confirm,
            cancel: taken.cancel,
            alt: taken.alt,
            stick_pressed,
            walk: taken.walk,
            pad: taken.pad,
            held: taken.held,
            right_stick: taken.right_stick,
            analog: taken.analog,
            clock: taken.clock,
        };
        step_event(&mut event, vfs, input, &mut slot.restore_position);
        let snapshot = Arc::new(FrameSnapshot::of(&event));
        drop(event);
        drop(slot);
        let mut p = lock(&shared.published);
        p.steps += 1;
        p.at = Some(Instant::now());
        p.previous = p.snapshot.replace(snapshot);
    }
}
