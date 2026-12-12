//! The order a scene world's mesh instances draw in (PhyreEngine's renderWorld 9f3c30 as the remaster has it;
//! re/spec/scene-render.md in the reverse-engineering notes).
//!
//! A world's draw list is gathered per block of bounds (a cluster's bounds in file order), in jobs of at most
//! 400 bounds. Each job sorts its entries; the jobs' lists are then merged by depth alone.

use glam::{Mat4, Vec3};

/// The most bounds one visibility job takes (PVisibilityCheck::startJobsForObjects).
const JOB_BOUNDS: usize = 400;

/// One mesh instance in a world's draw list.
#[derive(Debug, Clone)]
pub struct Entry<T> {
    /// The instance's draw object kind is 1 (the map set-up adds 100000000 to such an instance's key): it
    /// draws before every other.
    pub first: bool,
    /// The bounds' draw order key from the file (`m_render_order`).
    pub order: i32,
    pub depth: f32,
    pub item: T,
}

/// The depth a bounds sorts by: its centre's view-space z, as it is for the see-through passes (which ask
/// with index −1) and negated for the opaque ones (index 1).
pub fn depth(view: Mat4, world: Mat4, min: [f32; 3], size: [f32; 3], see_through: bool) -> f32 {
    let centre = Vec3::from(min) + Vec3::from(size) * 0.5;
    let z = (view * world).transform_point3(centre).z;
    if see_through { z } else { -z }
}

/// Whether `a` comes before `b` in a job's list (the job's compare): the first-marked, then the key's low
/// three digits, then its next two, then the smaller depth.
fn before<T>(a: &Entry<T>, b: &Entry<T>) -> std::cmp::Ordering {
    b.first
        .cmp(&a.first)
        .then((a.order % 1000).cmp(&(b.order % 1000)))
        .then(((a.order % 100_000) / 1000).cmp(&((b.order % 100_000) / 1000)))
        .then(a.depth.total_cmp(&b.depth))
}

/// A world's draw list from its blocks of entries (each block in file order). Entries the job's compare ties
/// keep their file order (the original's sort leaves their order to its algorithm).
pub fn world<T>(blocks: Vec<Vec<Entry<T>>>) -> Vec<T> {
    let mut lists: Vec<std::collections::VecDeque<Entry<T>>> = Vec::new();
    for block in blocks {
        let mut block = block.into_iter().peekable();
        while block.peek().is_some() {
            let mut job: Vec<Entry<T>> = block.by_ref().take(JOB_BOUNDS).collect();
            job.sort_by(before);
            lists.push(job.into());
        }
    }
    let mut out = Vec::new();
    // The merge: of the lists' heads the first-marked before one that is not, else the smaller depth; among
    // equals the earlier list.
    loop {
        let mut best: Option<usize> = None;
        for (i, list) in lists.iter().enumerate() {
            let Some(head) = list.front() else { continue };
            best = match best {
                None => Some(i),
                Some(b) => {
                    let kept = lists[b].front().expect("a kept list has a head");
                    let takes = if head.first == kept.first { head.depth < kept.depth } else { head.first };
                    Some(if takes { i } else { b })
                }
            };
        }
        let Some(b) = best else { break };
        out.push(lists[b].pop_front().expect("the chosen list has a head").item);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(first: bool, order: i32, depth: f32, item: u32) -> Entry<u32> {
        Entry { first, order, depth, item }
    }

    #[test]
    fn a_job_sorts_by_mark_key_digits_then_depth() {
        let block = vec![
            entry(false, 2033, 1.0, 0),
            entry(false, 33, 9.0, 1),
            entry(false, 5, 7.0, 2),
            entry(true, 900, 3.0, 3),
            entry(false, 1005, 0.0, 4),
            entry(false, 5, 2.0, 5),
        ];
        // The marked one; key 5 by depth; key 1005 (low digits 5, next digits 1); key 33 before 2033.
        assert_eq!(world(vec![block]), vec![3, 5, 2, 4, 1, 0]);
    }

    #[test]
    fn jobs_merge_by_depth_alone() {
        // Two blocks: each sorted by its keys, then interleaved by depth whatever the keys.
        let a = vec![entry(false, 1, 5.0, 0), entry(false, 2, 1.0, 1)];
        let b = vec![entry(false, 9, 3.0, 2), entry(true, 0, 8.0, 3)];
        assert_eq!(world(vec![a, b]), vec![3, 2, 0, 1]);
    }

    #[test]
    fn a_block_past_four_hundred_bounds_is_split() {
        let block: Vec<Entry<u32>> = (0..401).map(|i| entry(false, 400 - i, i as f32, i as u32)).collect();
        let out = world(vec![block]);
        // The first job (keys 400..1) comes out last key first; the one entry of the second job (key 0,
        // depth 400) merges by depth: after every entry of the first.
        assert_eq!(out[0], 399);
        assert_eq!(out[400], 400);
    }

    #[test]
    fn the_depth_is_the_centre_s_view_z() {
        let view = Mat4::from_translation(Vec3::new(0.0, 0.0, -10.0));
        let d = depth(view, Mat4::IDENTITY, [-1.0, -1.0, 1.0], [2.0, 2.0, 2.0], true);
        assert_eq!(d, -8.0);
        assert_eq!(depth(view, Mat4::IDENTITY, [-1.0, -1.0, 1.0], [2.0, 2.0, 2.0], false), 8.0);
    }
}
