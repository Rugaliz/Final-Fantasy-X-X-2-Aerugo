use super::*;
use crate::field::sound::{Callback, callbacks_step};
use crate::workers::Worker;

/// Two character workers with bodies: party character 0 (model 1) and a townsman (model 0x2001).
fn field() -> FieldState {
    let mut g = FieldState::default();
    for (w, (model, character)) in [(1u16, 0), (0x2001, -1)].into_iter().enumerate() {
        let mut wk = Worker::setup(1, w as u16);
        wk.set_i32(0x40, character);
        wk.set_position([10.0 * w as f32, -5.0, 3.0]);
        wk.set_pf(p::DIR_YAW, 0.5);
        wk.set_pf(p::YAW, 1.0);
        wk.set_u16(workers::FLAGS, wk.flags() | 4);
        g.workers.list.push(wk);
        let a = g.actor(w);
        (a.model, a.bind_kind, a.bind_id) = (Some(model), 1, model);
        let mut ch = crate::chr::Chr::allocate(model, crate::chr::Block::default());
        ch.set_i32(0x190, w as i32);
        ch.set_f32(0xbc, 0.25);
        ch.set_u8(0x736, 1);
        g.chrs.push(Some(ch));
        g.sync_bind(w);
    }
    g.workers.sys.state |= workers::state::ON | workers::state::CONTROL_ON;
    g
}

fn save() -> Vec<u8> {
    let mut save = vec![0xffu8; 0x6000];
    save[0x3d58] = 0;
    save[0xe4..0xe8].fill(0);
    save[0xe8..0xea].fill(0);
    save[0xbec..0xbee].fill(0);
    save
}

/// The queue's steps until it is empty: each step's head before it.
fn run(g: &mut FieldState, save: &[u8]) -> Vec<Callback> {
    let mut heads = Vec::new();
    while let Some(&(task, _)) = g.callbacks.front() {
        heads.push(task);
        callbacks_step(g, &[], save);
        assert!(heads.len() < 100, "{heads:?}");
    }
    heads
}

fn count(heads: &[Callback], task: Callback) -> usize {
    heads.iter().filter(|&&h| h == task).count()
}

#[test]
fn a_random_battle_on_the_fields_map() {
    let (mut g, mut save) = (field(), save());
    g.battle_start_field_side(&save);
    assert!(g.workers.list.iter().all(|w| w.flags() & 4 == 0));
    assert!(g.control_blocked() && g.controlled.is_none());
    assert_eq!(g.vibration.mask & 0xe, 0);
    // MUSIC: states 5 and 6 in one call.
    let heads = run(&mut g, &save);
    assert_eq!(heads, vec![Callback::BattleMusic; 9]);
    // Character 0 fights (its body goes over), the townsman's goes.
    g.bodies_to_battle(&[Some(1), None, Some(0x1001)]);
    g.event_removed_for_battle();
    assert!(g.chrs[0].is_some() && g.chrs[1].is_none());
    assert!(!g.workers.list[1].chr_bound() || g.workers.list[1].u32(workers::CHR) == 0);
    g.battle_end(&mut save, false, 0, 2);
    assert_eq!(end_kind(&g), 1);
    assert!(g.around_battle.returning && !g.world_undrawn());
    let heads = run(&mut g, &save);
    // CAMERA 2, SNDCLR 4, SNDREG 7 (group 0 alone), CHRREG 1 and one for the townsman's data, DONE 1; no DONE2
    // (the results screen comes instead).
    let counts =
        [Callback::Camera, Callback::MusicBack, Callback::SoundSets, Callback::BodiesBack, Callback::Done]
            .map(|t| count(&heads, t));
    assert_eq!(counts, [2, 4, 7, 2, 1]);
    assert_eq!(count(&heads, Callback::Done2), 0);
    assert_eq!(g.menu.map(|m| m.mode), Some(menu_mode::RESULTS));
    assert!(!g.around_battle.returning && end_kind(&g) == 0);
    for w in 0..2 {
        let (wk, ch) = (&g.workers.list[w], g.chrs[w].as_ref().unwrap());
        assert!(wk.flags() & 4 != 0 && wk.chr_bound());
        assert_eq!(ch.pos(), [10.0 * w as f32, (f64::from(-5.0f32) - 0.1) as f32, 3.0]);
        assert_eq!((ch.f32(crate::chr::HEADING), ch.f32(crate::chr::FACING)), (0.5, 1.0));
        // The event's own state, and no motion.
        assert_eq!((ch.f32(0xbc), ch.u8(0x736)), (0.25, 0));
    }
    // Control: held with the results up, back three frames after they close.
    crate::field::msg_to::status(&mut g);
    assert_eq!(g.around_battle.control_wait, 3);
    g.menu = None;
    for left in [2, 1, 0] {
        assert!(g.control_blocked());
        crate::field::msg_to::status(&mut g);
        assert_eq!(g.around_battle.control_wait, left);
    }
    assert!(!g.control_blocked());
}

#[test]
fn a_scripted_battle_on_its_own_map() {
    for (map_id, waits) in [(0x100, false), (level::BVYT00, true)] {
        let (mut g, mut save) = (field(), save());
        g.map_id = map_id;
        g.battle_start_field_side(&save);
        run(&mut g, &save);
        g.event_removed_for_battle();
        let map = g.take_map();
        g.map_before_battle.as_mut().unwrap().map = Some(Box::new(map));
        g.battle_map = Some(("battle".into(), None));
        g.map_id = 0x200;
        g.workers.sys.battle_return_params[0] = 0x10001;
        g.battle_end(&mut save, true, 0, 2);
        assert_eq!(end_kind(&g), 2);
        assert!(g.around_battle.map_again && g.world_undrawn() && g.battle_map.is_some());
        let mut scene_at = None;
        let mut heads = Vec::new();
        let mut undrawn = 0;
        while let Some(&(task, _)) = g.callbacks.front() {
            heads.push(task);
            undrawn += usize::from(g.world_undrawn());
            let due = g.around_battle.scene_due;
            callbacks_step(&mut g, &[], &save);
            if due && !g.around_battle.scene_due {
                scene_at = Some((task, count(&heads, task)));
            }
        }
        // MAPREG: 0 → 2 → 3 → 4, done: four steps; its third loads the scene, unless CHRREG's end does.
        assert_eq!(count(&heads, Callback::MapBack), 4);
        assert_eq!(scene_at, Some(if waits { (Callback::BodiesBack, 1) } else { (Callback::MapBack, 3) }));
        assert_eq!(heads[heads.len() - 2..], [Callback::Done, Callback::Done2]);
        // Not drawn until DONE.
        assert_eq!(undrawn, heads.len() - 1);
        assert_eq!((g.map_id, g.battle_map.is_none(), g.menu.is_none()), (map_id, true, true));
    }
}

#[test]
fn workers_stand_still_until_the_return_is_done() {
    let mut g = field();
    g.workers.list[1].set_u16(workers::FLAGS2, 0x8000);
    let runs = |g: &mut FieldState| [0, 1].map(|w| World::may_run(g, w));
    assert_eq!(runs(&mut g), [true, true]);
    g.workers.sys.holds |= 1;
    assert_eq!(runs(&mut g), [false, false]);
    g.workers.sys.holds ^= 3;
    assert_eq!(runs(&mut g), [false, true]);
}

/// A worker that asks for the body's place (01ca), one whose character left the party (020b) and one whose body the
/// battle hid.
#[test]
fn the_bodies_take_what_the_scripts_asked() {
    let (mut g, mut save) = (field(), save());
    let set = |g: &mut FieldState, w: usize, flags: u16| {
        let wk = &mut g.workers.list[w];
        wk.set_u16(workers::PLACE, wk.u16(workers::PLACE) | flags);
    };
    set(&mut g, 0, place::FROM_BODY | place::KEEPS_MOTION);
    set(&mut g, 1, place::BY_PARTY);
    g.workers.list[1].set_i32(0x40, 3);
    g.battle_start_field_side(&save);
    run(&mut g, &save);
    g.bodies_to_battle(&[Some(1)]);
    g.event_removed_for_battle();
    g.chrs[0].as_mut().unwrap().set_pos([7.0, 8.0, 9.0]);
    g.chrs[0].as_mut().unwrap().set_f32(crate::chr::HEADING, 2.0);
    let wk = &mut g.workers.list[0];
    wk.set_u8(BODY, wk.u8(BODY) | body::HIDDEN);
    g.battle_end(&mut save, true, 0, 2);
    run(&mut g, &save);
    assert_eq!(g.workers.list[0].position(), [7.0, 8.0, 9.0]);
    assert_eq!(g.workers.list[0].pf(p::YAW), 2.0);
    let ch = g.chrs[0].as_ref().unwrap();
    assert_eq!((ch.u8(0x180) & 1, ch.u8(0x736)), (1, 1));
    let hidden = |w: usize| g.chrs[w].as_ref().is_some_and(|c| c.u8(0x180) != 0);
    assert!(hidden(0) && hidden(1));
    // The asks are used up.
    let asks = place::FROM_BODY | place::KEEPS_MOTION | place::BY_PARTY;
    assert!(g.workers.list.iter().all(|w| w.u16(workers::PLACE) & asks == 0));
}
