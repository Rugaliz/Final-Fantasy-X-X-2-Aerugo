//! glTF 2.0 in its one-file form (`.glb`), as far as the game's models and motions need it: writing one, and reading what
//! 3D programs make of it.

use glam::{Mat4, Quat, Vec3};
use serde_json::{Value, json};

const MAGIC: u32 = 0x4654_6C67;
const JSON_CHUNK: u32 = 0x4E4F_534A;
const BIN_CHUNK: u32 = 0x004E_4942;

pub const U8: u32 = 5121;
pub const U16: u32 = 5123;
pub const U32: u32 = 5125;
pub const F32: u32 = 5126;

/// A file being written.
#[derive(Debug)]
pub struct Writer {
    pub json: Value,
    bin: Vec<u8>,
}

impl Default for Writer {
    fn default() -> Writer {
        let json = json!({
            "asset": { "version": "2.0", "generator": "Aerugo" },
            "scene": 0,
            "scenes": [{ "nodes": [] }],
        });
        Writer { json, bin: Vec::new() }
    }
}

impl Writer {
    /// Put a value behind those of a list of the file: its number there.
    pub fn push(&mut self, list: &str, value: Value) -> usize {
        let l = &mut self.json[list];
        if !l.is_array() {
            *l = json!([]);
        }
        let all = l.as_array_mut().expect("a list");
        all.push(value);
        all.len() - 1
    }

    fn view(&mut self, data: &[u8]) -> usize {
        while !self.bin.len().is_multiple_of(4) {
            self.bin.push(0);
        }
        let at = self.bin.len();
        self.bin.extend_from_slice(data);
        self.push("bufferViews", json!({ "buffer": 0, "byteOffset": at, "byteLength": data.len() }))
    }

    /// Numbers of a kind, `width` to an element; `bounds` for the positions and times, which must have them.
    pub fn floats(&mut self, values: &[f32], width: usize, bounds: bool) -> usize {
        let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
        let view = self.view(&bytes);
        let kind = ["SCALAR", "VEC2", "VEC3", "VEC4"].get(width - 1).copied().unwrap_or("MAT4");
        let mut a = json!({
            "bufferView": view, "componentType": F32, "count": values.len() / width, "type": kind,
        });
        if bounds && !values.is_empty() {
            let of = |f: fn(f32, f32) -> f32| -> Vec<f32> {
                (0..width)
                    .map(|k| values.iter().skip(k).step_by(width).copied().reduce(f).unwrap_or(0.0))
                    .collect()
            };
            a["min"] = json!(of(f32::min));
            a["max"] = json!(of(f32::max));
        }
        self.push("accessors", a)
    }

    pub fn shorts(&mut self, values: &[u16], width: usize) -> usize {
        let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
        let view = self.view(&bytes);
        let kind = ["SCALAR", "VEC2", "VEC3", "VEC4"][width - 1];
        let count = values.len() / width;
        self.push(
            "accessors",
            json!({ "bufferView": view, "componentType": U16, "count": count, "type": kind }),
        )
    }

    pub fn words(&mut self, values: &[u32]) -> usize {
        let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
        let view = self.view(&bytes);
        let count = values.len();
        self.push(
            "accessors",
            json!({ "bufferView": view, "componentType": U32, "count": count, "type": "SCALAR" }),
        )
    }

    /// A PNG file as a texture.
    pub fn picture(&mut self, name: &str, png: &[u8]) -> usize {
        let view = self.view(png);
        let image = self.push("images", json!({ "bufferView": view, "mimeType": "image/png", "name": name }));
        self.push("textures", json!({ "source": image }))
    }

    pub fn finish(mut self) -> Vec<u8> {
        while !self.bin.len().is_multiple_of(4) {
            self.bin.push(0);
        }
        self.json["buffers"] = json!([{ "byteLength": self.bin.len() }]);
        let mut text = self.json.to_string().into_bytes();
        while !text.len().is_multiple_of(4) {
            text.push(b' ');
        }
        let word = |v: u32| v.to_le_bytes();
        let whole = 12 + 8 + text.len() + 8 + self.bin.len();
        let mut out = Vec::with_capacity(whole);
        for v in [MAGIC, 2, whole as u32, text.len() as u32, JSON_CHUNK] {
            out.extend(word(v));
        }
        out.extend(&text);
        out.extend(word(self.bin.len() as u32));
        out.extend(word(BIN_CHUNK));
        out.extend(&self.bin);
        out
    }
}

/// A file read.
#[derive(Debug)]
pub struct Document {
    pub json: Value,
    bin: Vec<u8>,
}

/// A node's own place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Place {
    pub fn matrix(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.translation)
    }
}

fn number(v: &Value) -> Option<usize> {
    v.as_u64().and_then(|v| usize::try_from(v).ok())
}

impl Document {
    pub fn parse(d: &[u8]) -> Result<Document, String> {
        let word = |at: usize| d.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        if word(0) != Some(MAGIC) || word(4) != Some(2) {
            return Err("no binary glTF 2 file (.glb)".into());
        }
        let (mut json, mut bin, mut at) = (None, Vec::new(), 12);
        while let (Some(n), Some(kind)) = (word(at), word(at + 4)) {
            let chunk = d.get(at + 8..at + 8 + n as usize).ok_or("a file cut short")?;
            match kind {
                JSON_CHUNK => {
                    json = Some(serde_json::from_slice(chunk).map_err(|e| e.to_string())?);
                }
                BIN_CHUNK => bin = chunk.to_vec(),
                _ => {}
            }
            at += 8 + n as usize;
        }
        let json: Value = json.ok_or("a file without its description")?;
        if let Some(needs) = json["extensionsRequired"].as_array().filter(|l| !l.is_empty()) {
            let names: Vec<&str> = needs.iter().filter_map(Value::as_str).collect();
            return Err(format!("the file needs {}: export it without compression", names.join(", ")));
        }
        Ok(Document { json, bin })
    }

    pub fn list(&self, name: &str) -> &[Value] {
        self.json[name].as_array().map_or(&[], Vec::as_slice)
    }

    /// An accessor's elements as floats (whole numbers brought to 0..1 or −1..1 when it says so), and how many make one.
    pub fn floats(&self, accessor: &Value) -> Result<(Vec<f32>, usize), String> {
        let bad = || "an accessor that does not read".to_owned();
        let a = number(accessor).and_then(|n| self.list("accessors").get(n)).ok_or_else(bad)?;
        if !a["sparse"].is_null() {
            return Err("sparse accessors".into());
        }
        let count = number(&a["count"]).ok_or_else(bad)?;
        let kind = a["componentType"].as_u64().unwrap_or(0) as u32;
        let width = match a["type"].as_str() {
            Some("SCALAR") => 1,
            Some("VEC2") => 2,
            Some("VEC3") => 3,
            Some("VEC4") => 4,
            Some("MAT4") => 16,
            _ => return Err(bad()),
        };
        let size = match kind {
            5120 | U8 => 1,
            5122 | U16 => 2,
            U32 | F32 => 4,
            _ => return Err(bad()),
        };
        let view = number(&a["bufferView"]).and_then(|n| self.list("bufferViews").get(n)).ok_or_else(bad)?;
        let start = number(&view["byteOffset"]).unwrap_or(0) + number(&a["byteOffset"]).unwrap_or(0);
        let stride = number(&view["byteStride"]).unwrap_or(width * size);
        let normalized = a["normalized"].as_bool().unwrap_or(false);
        if count > self.bin.len() {
            return Err(bad());
        }
        let mut out = Vec::with_capacity(count * width);
        for i in 0..count {
            let at = i.checked_mul(stride).and_then(|n| n.checked_add(start)).ok_or_else(bad)?;
            let element = self.bin.get(at..at + width * size).ok_or_else(bad)?;
            for b in element.chunks_exact(size) {
                let (v, most) = match kind {
                    5120 => (f32::from(b[0] as i8), 127.0),
                    U8 => (f32::from(b[0]), 255.0),
                    5122 => (f32::from(i16::from_le_bytes([b[0], b[1]])), 32767.0),
                    U16 => (f32::from(u16::from_le_bytes([b[0], b[1]])), 65535.0),
                    U32 => (u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32, 1.0),
                    _ => (f32::from_le_bytes([b[0], b[1], b[2], b[3]]), 1.0),
                };
                out.push(if normalized { (v / most).max(-1.0) } else { v });
            }
        }
        Ok((out, width))
    }

    pub fn place(&self, node: usize) -> Place {
        let n = &self.list("nodes")[node];
        let of = |key: &str| -> Option<Vec<f32>> {
            n[key].as_array().map(|a| a.iter().map(|v| v.as_f64().unwrap_or(0.0) as f32).collect())
        };
        if let Some(m) = of("matrix").and_then(|m| <[f32; 16]>::try_from(m).ok()) {
            let (scale, rotation, translation) = Mat4::from_cols_array(&m).to_scale_rotation_translation();
            return Place { translation, rotation, scale };
        }
        let vec = |key, or: Vec3| of(key).filter(|v| v.len() == 3).map_or(or, |v| Vec3::from_slice(&v));
        Place {
            translation: vec("translation", Vec3::ZERO),
            rotation: of("rotation")
                .filter(|v| v.len() == 4)
                .map_or(Quat::IDENTITY, |v| Quat::from_slice(&v).normalize()),
            scale: vec("scale", Vec3::ONE),
        }
    }

    /// Each node's place in the scene.
    pub fn worlds(&self) -> Vec<Mat4> {
        let nodes = self.list("nodes");
        let mut parent = vec![None; nodes.len()];
        for (i, n) in nodes.iter().enumerate() {
            for c in n["children"].as_array().into_iter().flatten().filter_map(number) {
                if let Some(p) = parent.get_mut(c) {
                    *p = Some(i);
                }
            }
        }
        (0..nodes.len())
            .map(|i| {
                let (mut m, mut at, mut steps) = (self.place(i).matrix(), parent[i], 0);
                while let Some(p) = at.filter(|_| steps < nodes.len()) {
                    m = self.place(p).matrix() * m;
                    at = parent[p];
                    steps += 1;
                }
                m
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_reads_again() {
        let mut w = Writer::default();
        let a = w.floats(&[1.0, 2.0, 3.0, -4.0, 5.0, 6.0], 3, true);
        let b = w.shorts(&[7, 8, 9], 1);
        let c = w.words(&[70_000]);
        let child = w.push("nodes", json!({ "translation": [1, 0, 0] }));
        w.push("nodes", json!({ "children": [child], "scale": [2, 2, 2] }));
        let d = Document::parse(&w.finish()).unwrap();
        assert_eq!(d.floats(&json!(a)).unwrap(), (vec![1.0, 2.0, 3.0, -4.0, 5.0, 6.0], 3));
        assert_eq!(d.list("accessors")[a]["min"], json!([-4.0, 2.0, 3.0]));
        assert_eq!(d.floats(&json!(b)).unwrap(), (vec![7.0, 8.0, 9.0], 1));
        assert_eq!(d.floats(&json!(c)).unwrap().0, [70_000.0]);
        assert_eq!(d.worlds()[child].transform_point3(Vec3::ZERO), Vec3::new(2.0, 0.0, 0.0));
        assert!(d.floats(&json!(9)).is_err());
        assert!(Document::parse(b"glTF").is_err());
    }
}
