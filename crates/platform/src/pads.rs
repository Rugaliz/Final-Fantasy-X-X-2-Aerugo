//! Gamepads: which are there, and the buttons and sticks of the one in use as the game's pad word and axes.

use anyhow::{Result, anyhow};
use sdl3::event::Event;
use sdl3::gamepad::{Axis, Button, Gamepad};

/// The pad word's bits (the PlayStation 2 pad's).
pub mod bit {
    pub const L2: u32 = 0x1;
    pub const R2: u32 = 0x2;
    pub const L1: u32 = 0x4;
    pub const R1: u32 = 0x8;
    pub const TRIANGLE: u32 = 0x10;
    /// The scripts' confirm and cancel.
    pub const CONFIRM: u32 = 0x20;
    pub const CANCEL: u32 = 0x40;
    pub const SQUARE: u32 = 0x80;
    pub const SELECT: u32 = 0x100;
    pub const L3: u32 = 0x200;
    pub const R3: u32 = 0x400;
    pub const START: u32 = 0x800;
    pub const UP: u32 = 0x1000;
    pub const RIGHT: u32 = 0x2000;
    pub const DOWN: u32 = 0x4000;
    pub const LEFT: u32 = 0x8000;
    pub const DIRECTIONS: u32 = UP | RIGHT | DOWN | LEFT;
}

/// A push of a stick shorter than this is none (what a stick at rest gives).
const REST: f32 = 0.2;
/// From here on a trigger is held, and a stick points somewhere.
const HELD: f32 = 0.5;

/// A pad's state.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PadState {
    pub connected: bool,
    /// The game's pad word (the held buttons through the bindings: the app fills it from `held`).
    pub buttons: u32,
    /// The buttons held, by the remaster's pad button numbers (bit n: 11 X, 12 A, 13 B, 14 Y, 15 LB, 16 RB, 17 LT,
    /// 18 RT, 19 Back, 20 Start, 21 LS, 22 RS, 23 up, 24 right, 25 down, 26 left).
    pub held: u32,
    /// The sticks, −1..1 (x right, y up).
    pub left: [f32; 2],
    pub right: [f32; 2],
}

impl PadState {
    /// The directions the left stick points in, as the d-pad's bits.
    pub fn stick_directions(&self) -> u32 {
        let [x, y] = self.left;
        let of = |on: bool, b: u32| if on { b } else { 0 };
        of(y > HELD, bit::UP) | of(x > HELD, bit::RIGHT) | of(y < -HELD, bit::DOWN) | of(x < -HELD, bit::LEFT)
    }

    fn active(&self) -> bool {
        self.held != 0 || self.left != [0.0; 2] || self.right != [0.0; 2]
    }

    /// The pad button numbers held.
    pub fn held_numbers(&self) -> Vec<u8> {
        (0..32).filter(|&n| self.held & (1 << n) != 0).collect()
    }
}

/// A stick's place from its axes' values (SDL's y points down).
fn stick(x: i16, y: i16) -> [f32; 2] {
    let v = [f32::from(x) / 32767.0, -f32::from(y) / 32767.0].map(|v| v.clamp(-1.0, 1.0));
    if v[0].hypot(v[1]) < REST { [0.0; 2] } else { v }
}

/// The gamepads that are plugged in.
pub struct Pads {
    system: sdl3::GamepadSubsystem,
    open: Vec<Gamepad>,
    /// Each pad's sticks as it came, until they move: some pads read every axis at its end until their first report
    /// (a Logitech Dual Action reads up-left on both), so their sticks count only once they have moved.
    first_axes: Vec<Option<[i16; 4]>>,
    /// The one that was used last.
    used: usize,
    rumble: [u16; 2],
}

impl std::fmt::Debug for Pads {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pads").field("open", &self.open.len()).finish_non_exhaustive()
    }
}

impl Pads {
    pub fn new(sdl: &sdl3::Sdl) -> Result<Pads> {
        let system = sdl.gamepad().map_err(|e| anyhow!("gamepads: {e}"))?;
        let mut pads = Pads { system, open: Vec::new(), first_axes: Vec::new(), used: 0, rumble: [0; 2] };
        for id in pads.system.gamepads().unwrap_or_default() {
            pads.add(id);
        }
        Ok(pads)
    }

    fn add(&mut self, id: sdl3::joystick::JoystickId) {
        if self.open.iter().any(|p| p.id().is_ok_and(|i| i == id)) {
            return;
        }
        match self.system.open(id) {
            Ok(p) => {
                log::info!("gamepad: {}", p.name().unwrap_or_default());
                self.first_axes.push(Some(axes(&p)));
                self.open.push(p);
            }
            Err(e) => log::warn!("gamepad: {e}"),
        }
    }

    /// A pad plugged in or out.
    pub fn handle_event(&mut self, event: &Event) {
        match event {
            Event::GamepadAdded { which, .. } => self.add(*which),
            Event::GamepadRemoved { .. } => {
                let kept: Vec<bool> = self.open.iter().map(Gamepad::connected).collect();
                let mut k = kept.iter();
                self.first_axes.retain(|_| *k.next().unwrap_or(&false));
                self.open.retain(Gamepad::connected);
                self.used = 0;
            }
            _ => {}
        }
    }

    /// The state of the pad in use (its buttons held; the pad word is the bindings' to make).
    pub fn state(&mut self) -> PadState {
        for (p, first) in self.open.iter().zip(self.first_axes.iter_mut()) {
            if first.is_some_and(|a| a != axes(p)) {
                *first = None;
            }
        }
        let states: Vec<PadState> = self
            .open
            .iter()
            .zip(&self.first_axes)
            .map(|(p, first)| {
                let mut s = read(p);
                if first.is_some() {
                    (s.left, s.right) = ([0.0; 2], [0.0; 2]);
                }
                s
            })
            .collect();
        if !states.get(self.used).is_some_and(PadState::active)
            && let Some(i) = states.iter().position(PadState::active)
        {
            self.used = i;
        }
        states.get(self.used).copied().unwrap_or_default()
    }

    /// The motors of the pad in use (the big, slow one and the small, fast one), until they are set again.
    pub fn rumble(&mut self, big: u8, small: u8) {
        let levels = [big, small].map(|v| u16::from(v) * 257);
        if levels == [0; 2] && self.rumble == [0; 2] {
            return;
        }
        self.rumble = levels;
        if let Some(p) = self.open.get_mut(self.used) {
            // (A pad without motors says so each time: nothing to do about it.)
            p.set_rumble(levels[0], levels[1], 500).ok();
        }
    }
}

/// A pad's stick axes.
fn axes(p: &Gamepad) -> [i16; 4] {
    [Axis::LeftX, Axis::LeftY, Axis::RightX, Axis::RightY].map(|a| p.axis(a))
}

fn read(p: &Gamepad) -> PadState {
    let buttons = [
        (Button::West, 11),
        (Button::South, 12),
        (Button::East, 13),
        (Button::North, 14),
        (Button::LeftShoulder, 15),
        (Button::RightShoulder, 16),
        (Button::Back, 19),
        (Button::Start, 20),
        (Button::LeftStick, 21),
        (Button::RightStick, 22),
        (Button::DPadUp, 23),
        (Button::DPadRight, 24),
        (Button::DPadDown, 25),
        (Button::DPadLeft, 26),
    ];
    let mut held = buttons.into_iter().filter(|b| p.button(b.0)).fold(0u32, |w, b| w | 1 << b.1);
    for (axis, n) in [(Axis::TriggerLeft, 17), (Axis::TriggerRight, 18)] {
        if f32::from(p.axis(axis)) / 32767.0 > HELD {
            held |= 1 << n;
        }
    }
    PadState {
        connected: true,
        buttons: 0,
        held,
        left: stick(p.axis(Axis::LeftX), p.axis(Axis::LeftY)),
        right: stick(p.axis(Axis::RightX), p.axis(Axis::RightY)),
    }
}

/// The presses of the pad's buttons, with a held direction pressed again and again (as the game's menus take it: after
/// 0.2333 s, then every 0.1333 s).
#[derive(Debug, Clone, Copy, Default)]
pub struct Presses {
    last: u32,
    wait: f32,
}

impl Presses {
    /// The buttons let go and the ones pressed (the directions' repeats with them) after `dt` seconds.
    pub fn step(&mut self, buttons: u32, dt: f32) -> (u32, u32) {
        let mut pressed = buttons & !self.last;
        let released = self.last & !buttons;
        let directions = buttons & bit::DIRECTIONS;
        if directions == 0 || directions != self.last & bit::DIRECTIONS {
            self.wait = 0.2333;
        } else {
            self.wait -= dt;
            if self.wait <= 0.0 {
                self.wait = 0.1333;
                pressed |= directions;
            }
        }
        self.last = buttons;
        (released, pressed)
    }
}

/// A pad of SDL's own making, for tests and runs with nobody at the pad.
#[derive(Debug)]
pub struct VirtualPad {
    raw: *mut sdl3::sys::joystick::SDL_Joystick,
    id: sdl3::sys::joystick::SDL_JoystickID,
}

impl VirtualPad {
    /// Plug one in (the joystick subsystem must run).
    pub fn new() -> Result<VirtualPad> {
        use sdl3::sys::joystick::{
            SDL_AttachVirtualJoystick, SDL_JOYSTICK_TYPE_GAMEPAD, SDL_OpenJoystick, SDL_VirtualJoystickDesc,
        };
        let desc = SDL_VirtualJoystickDesc {
            r#type: SDL_JOYSTICK_TYPE_GAMEPAD.0 as u16,
            naxes: 6,
            nbuttons: 15,
            button_mask: 0x7fff,
            axis_mask: 0x3f,
            name: c"Aerugo test pad".as_ptr(),
            ..Default::default()
        };
        // SAFETY: the description lives through the call, and SDL copies what it keeps (the name with it).
        let id = unsafe { SDL_AttachVirtualJoystick(&desc) };
        // SAFETY: opening an id SDL just gave (a bad one gives null).
        let raw = unsafe { SDL_OpenJoystick(id) };
        if raw.is_null() {
            return Err(anyhow!("virtual pad: {}", sdl3::get_error()));
        }
        Ok(VirtualPad { raw, id })
    }

    pub fn button(&mut self, b: Button, down: bool) {
        // SAFETY: the joystick is open.
        unsafe { sdl3::sys::joystick::SDL_SetJoystickVirtualButton(self.raw, b as i32, down) };
    }

    pub fn axis(&mut self, a: Axis, v: i16) {
        // SAFETY: the joystick is open.
        unsafe { sdl3::sys::joystick::SDL_SetJoystickVirtualAxis(self.raw, a as i32, v) };
    }
}

impl Drop for VirtualPad {
    fn drop(&mut self) {
        // SAFETY: the joystick is open and its id is SDL's.
        unsafe {
            sdl3::sys::joystick::SDL_CloseJoystick(self.raw);
            sdl3::sys::joystick::SDL_DetachVirtualJoystick(self.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_resting_stick_is_still() {
        assert_eq!(stick(3000, -3000), [0.0; 2]);
        assert_eq!(stick(0, -32768), [0.0, 1.0]);
        let s = PadState { left: [0.9, -0.6], ..PadState::default() };
        assert_eq!(s.stick_directions(), bit::RIGHT | bit::DOWN);
    }

    #[test]
    fn held_directions_repeat() {
        let mut p = Presses::default();
        assert_eq!(p.step(bit::UP | bit::CONFIRM, 0.0), (0, bit::UP | bit::CONFIRM));
        assert_eq!(p.step(bit::UP | bit::CONFIRM, 0.1), (0, 0));
        assert_eq!(p.step(bit::UP | bit::CONFIRM, 0.2), (0, bit::UP));
        assert_eq!(p.step(bit::UP, 0.1), (bit::CONFIRM, 0));
        assert_eq!(p.step(bit::UP, 0.1), (0, bit::UP));
        assert_eq!(p.step(0, 0.1), (bit::UP, 0));
    }

    /// A pad of SDL's own: its buttons, triggers and sticks come as the game's word and axes, and it may be unplugged.
    #[test]
    fn reads_a_pad() {
        sdl3::hint::set("SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS", "1");
        let sdl = sdl3::init().unwrap();
        let mut pads = Pads::new(&sdl).unwrap();
        let before = pads.open.len();
        let mut pad = VirtualPad::new().unwrap();
        let mut events = sdl.event_pump().unwrap();
        let mut pump = |pads: &mut Pads| {
            for _ in 0..3 {
                for e in events.poll_iter() {
                    pads.handle_event(&e);
                }
            }
        };
        pump(&mut pads);
        assert_eq!(pads.open.len(), before + 1);
        pads.used = before;
        pad.button(Button::South, true);
        pad.button(Button::DPadLeft, true);
        pad.axis(Axis::LeftY, -32768);
        pad.axis(Axis::TriggerRight, 32767);
        pump(&mut pads);
        // (The pad word is the bindings' to make: the state gives the remaster's pad numbers held.)
        let s = pads.state();
        assert_eq!(s.held, 1 << 12 | 1 << 26 | 1 << 18, "{s:?}");
        assert_eq!((s.connected, s.left), (true, [0.0, 1.0]));
        drop(pad);
        pump(&mut pads);
        assert_eq!(pads.open.len(), before);
    }
}
