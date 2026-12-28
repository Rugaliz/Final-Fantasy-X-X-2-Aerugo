//! Writing a changed cluster: words of its objects set, a string of its own replaced, and new buffers put in the place of
//! those at its end. All else stays byte for byte.

use crate::phyre::{Cluster, ObjectId, Pointer};

/// The header's words that count what this changes.
const USER_DATA_SIZE: usize = 13;
const INDEX_BUFFER_SIZE: usize = 18;
const VERTEX_BUFFER_SIZE: usize = 19;
const TEXTURE_BUFFER_SIZE: usize = 20;

#[derive(Debug)]
pub struct ClusterWriter<'a> {
    of: &'a Cluster,
    /// The file up to its buffers.
    head: Vec<u8>,
    /// Strings to put behind the cluster's own.
    strings: Vec<u8>,
    pub indices: Vec<u8>,
    pub vertices: Vec<u8>,
    pub texture: Vec<u8>,
}

impl<'a> ClusterWriter<'a> {
    pub fn new(of: &'a Cluster) -> ClusterWriter<'a> {
        ClusterWriter {
            of,
            head: of.data()[..of.index_buffer.start].to_vec(),
            strings: Vec::new(),
            indices: of.index_buffer().to_vec(),
            vertices: of.vertex_buffer().to_vec(),
            texture: of.texture_data().to_vec(),
        }
    }

    /// Set a number of an object (as wide as the member is).
    pub fn set(&mut self, object: ObjectId, member: &str, value: u32) -> Result<(), String> {
        let at = self.of.member_range(object, member).ok_or_else(|| format!("no member {member}"))?;
        let n = at.len().min(4);
        self.head[at.start..at.start + n].copy_from_slice(&value.to_le_bytes()[..n]);
        Ok(())
    }

    pub fn set_floats(&mut self, object: ObjectId, member: &str, values: &[f32]) -> Result<(), String> {
        let at = self.of.member_range(object, member).ok_or_else(|| format!("no member {member}"))?;
        let to = self.head.get_mut(at.start..at.start + 4 * values.len()).ok_or("past the end")?;
        for (b, v) in to.chunks_exact_mut(4).zip(values) {
            b.copy_from_slice(&v.to_le_bytes());
        }
        Ok(())
    }

    /// Replace the string a member points at (one of the cluster's own data).
    pub fn set_string(&mut self, object: ObjectId, member: &str, value: &str) -> Result<(), String> {
        let Some(Pointer::User(u)) = self.of.pointer(object, member) else {
            return Err(format!("{member} is no string"));
        };
        let fixup = &self.of.user_fixups[u];
        let offset = self.of.header.user_fixup_data_size as usize + self.strings.len();
        self.strings.extend_from_slice(value.as_bytes());
        self.strings.push(0);
        // (The record: its type, its size and where it lies.)
        for (k, v) in [(1, value.len() + 1), (2, offset)] {
            self.head[fixup.record + 4 * k..][..4].copy_from_slice(&(v as u32).to_le_bytes());
        }
        Ok(())
    }

    pub fn finish(mut self) -> Vec<u8> {
        let mut word =
            |k: usize, v: usize| self.head[4 * k..][..4].copy_from_slice(&(v as u32).to_le_bytes());
        word(USER_DATA_SIZE, self.of.header.user_fixup_data_size as usize + self.strings.len());
        word(INDEX_BUFFER_SIZE, self.indices.len());
        word(VERTEX_BUFFER_SIZE, self.vertices.len());
        word(TEXTURE_BUFFER_SIZE, self.texture.len());
        let end = self.of.user_data.end;
        [&self.head[..end], &self.strings, &self.head[end..], &self.indices, &self.vertices, &self.texture]
            .concat()
    }
}
