//! Making a changed game file out of the game's own and a mod's file in a common format (see [`aerugo_vfs::mods`]).

pub mod cluster;
pub mod gltf;
pub mod model;
pub mod picture;
pub mod sound;
pub mod table;

use aerugo_vfs::mods::{Change, Convert};

use crate::phyre::Cluster;

/// The conversions of all the formats the mods may use.
#[derive(Debug, Clone, Copy, Default)]
pub struct Converter;

impl Convert for Converter {
    fn convert(&self, path: &str, base: &[u8], changes: &[(&Change, Vec<u8>)]) -> Result<Vec<u8>, String> {
        let mut made = base.to_vec();
        if path.ends_with(".dds.phyre") {
            // (A picture replaces the whole: the last is all that counts.)
            if let Some((c, data)) = changes.last() {
                let cluster = Cluster::parse(made).map_err(|e| format!("the game's file: {e}"))?;
                let had_levels = picture::has_levels(&cluster);
                let picture = picture::Picture::read(&c.name, data)?;
                made = picture::into_cluster(&cluster, &picture.with_levels(had_levels))?;
            }
            return Ok(made);
        }
        if path.ends_with(".dae.phyre") {
            // (A model replaces the whole too.)
            if let Some((_, data)) = changes.last() {
                let cluster = Cluster::parse(made).map_err(|e| format!("the game's file: {e}"))?;
                made = model::into_cluster(&cluster, data)?;
            }
            return Ok(made);
        }
        if path.ends_with(".mgrp") {
            for (c, data) in changes {
                let own = path.rsplit('/').next().unwrap_or(path).trim_end_matches(".mgrp");
                made = model::into_motions(&made, data, own).map_err(|e| format!("{}: {e}", c.name))?;
            }
            return Ok(made);
        }
        if table::is_table(path) {
            for (c, data) in changes {
                made = table::changed(path, &made, data).map_err(|e| format!("{}: {e}", c.name))?;
            }
            return Ok(made);
        }
        Err("nothing is made of such a file".into())
    }
}
