//! The menu script files (`menu/battle_script.bin`, `menu_script.bin`, `system_script.bin`): named layout values
//! and named scenes of 2D animation.
//!
//! The file starts with sixteen offsets of value buckets, sixteen of scene buckets (a name's bucket is the XOR of
//! its bytes, low four bits), the offset of the program table and sixteen layer lists (scenes drawn together).
//! A value entry is a word (the name's offset, in the top byte how many words of values follow) and its words.
//! A scene entry is its name's offset, its track list and an offset for its parts; a track runs a program of
//! 16-bit words (an instruction's low 11 bits pick it; see [`Op`]).

use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuScriptError {
    Truncated,
}

impl std::fmt::Display for MenuScriptError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("menu script: truncated")
    }
}

impl std::error::Error for MenuScriptError {}

/// An instruction's kind (the low 11 bits of its first word).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    /// The track ends.
    End,
    Skip,
    /// Wait until the track of the program it names stops.
    WaitTrack,
    /// Wait some frames.
    Wait,
    Box,
    Line,
    /// A part of the menu textures (`part`), at a scale in percent.
    Image,
    Text,
    /// Go back to the loop's start some times (or always).
    Repeat,
    /// The loop's start.
    LoopStart,
    /// A moving picture of the menu (Lulu's, Wakka's reels), with its own numbers.
    Picture,
    Unknown(u16),
}

impl Op {
    pub fn of(word: u16) -> Op {
        match word & 0x7ff {
            0 => Op::End,
            1 => Op::Skip,
            2 => Op::WaitTrack,
            3 => Op::Wait,
            4 => Op::Box,
            5 => Op::Line,
            6 => Op::Image,
            7 => Op::Text,
            8 => Op::Repeat,
            9 => Op::LoopStart,
            10 => Op::Picture,
            n => Op::Unknown(n),
        }
    }

    /// The instruction's length in 16-bit words.
    pub fn words(self) -> usize {
        match self {
            Op::Box | Op::Line => 10,
            Op::Image | Op::Text => 12,
            Op::Picture => 16,
            _ => 2,
        }
    }
}

/// A scene: its name, its tracks' programs (word positions are from a program's start) and its parts' offset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scene {
    pub name: String,
    pub offset: [i16; 2],
    /// The program of each track (an index into [`MenuScript::programs`]).
    pub tracks: Vec<usize>,
    /// The file's word that names each track (what a wait on a track compares).
    pub track_ids: Vec<u32>,
}

/// A menu script file.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MenuScript {
    values: HashMap<String, Vec<u32>>,
    pub scenes: Vec<Scene>,
    /// The scenes of each layer, in their draw order (indices into `scenes`).
    pub layers: Vec<Vec<usize>>,
    /// The programs the tracks run, each as its words up to its end.
    pub programs: Vec<Vec<u16>>,
}

fn u16_at(d: &[u8], at: usize) -> Result<u16, MenuScriptError> {
    d.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]])).ok_or(MenuScriptError::Truncated)
}

fn u32_at(d: &[u8], at: usize) -> Result<u32, MenuScriptError> {
    d.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).ok_or(MenuScriptError::Truncated)
}

fn name_at(d: &[u8], at: usize) -> Result<String, MenuScriptError> {
    let rest = d.get(at..).ok_or(MenuScriptError::Truncated)?;
    let end = rest.iter().position(|&b| b == 0).ok_or(MenuScriptError::Truncated)?;
    Ok(rest[..end].iter().map(|&b| char::from(b)).collect())
}

/// A program's words, to the last instruction a jump-free walk reaches.
fn program_at(d: &[u8], at: usize) -> Result<Vec<u16>, MenuScriptError> {
    let mut words = Vec::new();
    loop {
        let op = Op::of(u16_at(d, at + words.len() * 2)?);
        let start = words.len();
        for k in 0..op.words() {
            words.push(u16_at(d, at + (start + k) * 2)?);
        }
        if op == Op::End {
            return Ok(words);
        }
    }
}

impl MenuScript {
    pub fn parse(d: &[u8]) -> Result<MenuScript, MenuScriptError> {
        let mut s = MenuScript::default();
        for bucket in 0..16 {
            let at = u32_at(d, bucket * 4)? as usize;
            if at == 0 {
                continue;
            }
            let mut entry = at + 4;
            for _ in 0..u32_at(d, at)? {
                let word = u32_at(d, entry)?;
                let count = (word >> 24) as usize;
                let values =
                    (0..count).map(|k| u32_at(d, entry + 4 + 4 * k)).collect::<Result<Vec<u32>, _>>()?;
                s.values.insert(name_at(d, (word & 0x00ff_ffff) as usize)?, values);
                entry += 4 * (count + 1);
            }
        }
        let table = u32_at(d, 0x80)? as usize;
        let mut program_index: HashMap<usize, usize> = HashMap::new();
        let mut scene_at: Vec<(usize, usize)> = Vec::new();
        for bucket in 0..16 {
            let at = u32_at(d, 0x40 + bucket * 4)? as usize;
            if at == 0 {
                continue;
            }
            for k in 0..u32_at(d, at)? as usize {
                let e = at + 4 + 12 * k;
                let list = (u32_at(d, e + 4)? & 0x3fff_ffff) as usize;
                let mut scene = Scene {
                    name: name_at(d, u32_at(d, e)? as usize)?,
                    offset: [u16_at(d, e + 8)? as i16, u16_at(d, e + 10)? as i16],
                    tracks: Vec::new(),
                    track_ids: Vec::new(),
                };
                for t in 0..u32_at(d, list)? as usize {
                    let id = u32_at(d, list + 4 + 20 * t)? & 0x3fff_ffff;
                    let program = u32_at(d, table + 4 * id as usize)? as usize;
                    let next = s.programs.len();
                    let index = *program_index.entry(program).or_insert(next);
                    if index == next {
                        s.programs.push(program_at(d, program)?);
                    }
                    scene.tracks.push(index);
                    scene.track_ids.push(id);
                }
                scene_at.push((e, s.scenes.len()));
                s.scenes.push(scene);
            }
        }
        for layer in 0..16 {
            let at = u32_at(d, 0x90 + layer * 4)? as usize;
            let mut list = Vec::new();
            if at != 0 {
                for k in 0..u32_at(d, at)? as usize {
                    let e = u32_at(d, at + 4 + 4 * k)? as usize;
                    if let Some(&(_, i)) = scene_at.iter().find(|(p, _)| *p == e) {
                        list.push(i);
                    }
                }
            }
            s.layers.push(list);
        }
        Ok(s)
    }

    /// A named value's words.
    pub fn value(&self, name: &str) -> Option<&[u32]> {
        self.values.get(name).map(Vec::as_slice)
    }

    /// A named value's word `k` as a colour word.
    pub fn color(&self, name: &str) -> Option<u32> {
        self.value(name)?.first().copied()
    }

    /// A named value's first words as whole numbers (the menu keeps them as shorts).
    pub fn numbers<const N: usize>(&self, name: &str) -> Option<[i16; N]> {
        let v = self.value(name)?;
        let mut out = [0; N];
        for (o, w) in out.iter_mut().zip(v.get(..N)?) {
            *o = *w as i16;
        }
        Some(out)
    }

    /// The scene of a name.
    pub fn scene(&self, name: &str) -> Option<usize> {
        self.scenes.iter().position(|s| s.name == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instruction_lengths() {
        assert_eq!(Op::of(0x8806).words(), 12);
        assert_eq!(Op::of(0x1004), Op::Box);
        assert_eq!(Op::of(0).words(), 2);
    }

    #[test]
    fn reads_values_and_scenes() {
        let mut d = vec![0u8; 0x200];
        let put = |d: &mut Vec<u8>, at: usize, v: u32| d[at..at + 4].copy_from_slice(&v.to_le_bytes());
        // A value "ab" (bucket 'a' ^ 'b' = 3) with two words.
        put(&mut d, 3 * 4, 0xd0);
        put(&mut d, 0xd0, 1);
        put(&mut d, 0xd4, 0x0200_0100);
        put(&mut d, 0xd8, 7);
        put(&mut d, 0xdc, 9);
        d[0x100..0x103].copy_from_slice(b"ab\0");
        // A scene "c" (bucket 3) with one track that ends at once.
        put(&mut d, 0x40 + 3 * 4, 0x110);
        put(&mut d, 0x110, 1);
        put(&mut d, 0x114, 0x130);
        put(&mut d, 0x118, 0x140);
        d[0x130..0x132].copy_from_slice(b"c\0");
        put(&mut d, 0x140, 1);
        put(&mut d, 0x144, 0);
        put(&mut d, 0x80, 0x160);
        put(&mut d, 0x160, 0x170);
        put(&mut d, 0x90, 0x180);
        put(&mut d, 0x180, 1);
        put(&mut d, 0x184, 0x114);
        let s = MenuScript::parse(&d).unwrap();
        assert_eq!(s.numbers::<2>("ab"), Some([7, 9]));
        assert_eq!(s.scenes[0].name, "c");
        assert_eq!(s.programs[0], vec![0, 0]);
        assert_eq!(s.layers[0], vec![0]);
    }
}
