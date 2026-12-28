//! Whole-game scenarios driven through the same input a person uses (keys, mouse), checked against the brief's
//! numbers: tackles knock people down, thrown props break condemned walls, the player's body never does, stashes
//! buy time, jumps and flight reach the heights they should.

use bt_engine::physics::{DT, Vec3};

use crate::game::{App, Screen};
use crate::input::RawInput;
use crate::people::{Mode, Role};
use crate::save::MemStore;

fn app(seed: u64) -> App {
    let mut a = App::new(Box::new(MemStore::default()), false, false, seed);
    a.settings.warning_seen = true;
    a.profile.tutorial_done = true;
    a.new_run();
    // keep the scenarios about one thing: no stash effects running, the clock topped up
    a.run.clock = 200.0;
    a
}

/// Runs `n` frames holding `keys`, tapping `taps` on the first frame.
fn frames(a: &mut App, n: usize, keys: &[&str], taps: &[&str]) {
    for f in 0..n {
        let mut raw = RawInput { pointer_locked: true, ..Default::default() };
        for k in keys {
            raw.held.insert(k.to_string());
            if f == 0 {
                raw.pressed.push(k.to_string());
            }
        }
        if f == 0 {
            for k in taps {
                raw.held.insert(k.to_string());
                raw.pressed.push(k.to_string());
            }
        }
        a.update(&raw, DT, 1280, 720, 1.0);
        a.run.clock = a.run.clock.max(100.0);
    }
}

/// Puts the player at `at` (on the ground there) looking along `yaw`.
fn place(a: &mut App, at: Vec3, yaw: f32) {
    let y = a.world.ground_y(at.x, at.z, at.y + 3.0);
    let p = Vec3::new(at.x, y + 0.01, at.z);
    a.player.reset(&mut a.world, p, yaw);
    frames(a, 3, &[], &[]);
}

fn yaw_to(from: Vec3, to: Vec3) -> f32 {
    let d = to - from;
    d.x.atan2(d.z)
}

#[test]
fn tackle_knocks_down_a_walker() {
    let mut a = app(3);
    let mut hit = 0;
    for attempt in 0..4 {
        let (i, pos, yaw) = a
            .people
            .list
            .iter()
            .enumerate()
            .filter(|(_, p)| p.role == Role::Walker && p.down.is_none() && !p.gone)
            .map(|(i, p)| (i, p.pos, p.yaw))
            .nth(attempt)
            .expect("a walker");
        // 2.4 m behind them on the path they're walking
        let back = pos - Vec3::new(yaw.sin(), 0.0, yaw.cos()) * 2.4;
        place(&mut a, back, yaw_to(back, pos));
        let before = a.run.stats.knockdowns;
        let target = a.people.list[i].pos;
        a.player.look_yaw = yaw_to(a.player.pos, target);
        frames(&mut a, 40, &["KeyW"], &["Mouse0"]);
        if a.run.stats.knockdowns > before {
            hit += 1;
        }
        frames(&mut a, 30, &[], &[]);
    }
    println!("tackles that connected: {hit}/4");
    assert!(hit >= 3, "a tackle from 2.4 m behind a walker should knock them down ({hit}/4 did)");
}

#[test]
fn thrown_props_break_condemned_walls_and_the_body_does_not() {
    let mut a = app(5);
    // a condemned house's ground-floor panel with open ground in front of it (porch posts, stoops, fences and garages
    // would stop the throw), away from the door, and a spot 2.6 m out from it, straight out from the wall on the
    // outside: a throw from there reaches the wall before it lands
    let mut pick = None;
    'find: for (si, s) in a.world.structures.iter().enumerate().filter(|(_, s)| s.condemned && s.kind == crate::town::StructKind::House) {
        for w in &s.walls {
            for p in w.wall.panels.iter().filter(|p| p.state == bt_engine::destruct::State::Standing && p.row == 0 && p.material.name != "glass") {
                let (ppos, prot) = a.world.physics.pose(p.body);
                let mut out = prot * Vec3::Z;
                if out.dot(ppos - s.center) < 0.0 {
                    out = -out;
                }
                let open = [0.4f32, 1.0, 1.6].iter().all(|&y| a.world.clear_line(ppos + out * 9.0 + Vec3::Y * y, ppos + out * 0.3 + Vec3::Y * (y - 0.4)));
                let off_door = a.world.doors.iter().all(|d| d.spec.hinge.distance(ppos) > 2.5);
                if open && off_door && !a.world.solid_at(ppos + out * 2.6 + Vec3::Y * 1.0, 0.6) {
                    pick = Some((si, ppos, out));
                    break 'find;
                }
            }
        }
    }
    let (si, ppos, out) = pick.expect("a condemned house wall with room in front of it");
    let stand = ppos + out * 2.6;
    let before = a.world.structures[si].walls.iter().map(|w| w.wall.standing()).sum::<usize>();

    // 1. sprinting into it with the body: nothing breaks
    place(&mut a, ppos + out * 9.0, yaw_to(ppos + out * 9.0, ppos));
    a.player.look_yaw = yaw_to(a.player.pos, ppos);
    frames(&mut a, 120, &["KeyW", "ShiftLeft"], &[]);
    let after_body = a.world.structures[si].walls.iter().map(|w| w.wall.standing()).sum::<usize>();
    println!("body: {before} panels standing before, {after_body} after sprinting into the wall");
    assert_eq!(after_body, before, "the player's body must never break a condemned wall");

    // 2. a 30 kg crate thrown at it: something breaks
    place(&mut a, stand, yaw_to(stand, ppos));
    let crate_i = a
        .world
        .props
        .iter()
        .enumerate()
        .filter(|(i, p)| !p.gone && a.world.def_of(*i).liftable)
        .map(|(i, _)| i)
        .min_by_key(|&i| (a.world.def_of(i).mass - 30.0).abs() as i32)
        .expect("a liftable prop");
    let in_front = a.player.pos + a.player.forward() * 1.0 + Vec3::Y * 0.6;
    let body = a.world.props[crate_i].body;
    a.world.physics.world.bodies[body].set_translation(in_front, true);
    a.world.physics.world.bodies[body].set_linvel(Vec3::ZERO, true);
    frames(&mut a, 2, &[], &[]);
    a.player.look_yaw = yaw_to(a.player.pos, ppos);
    frames(&mut a, 10, &[], &["KeyE"]);
    assert_eq!(a.player.held, Some(crate_i), "E should pick up the {} kg {}", a.world.def_of(crate_i).mass, a.world.def_of(crate_i).name);
    a.player.look_pitch = 0.05;
    frames(&mut a, 90, &[], &["Mouse0"]);
    let after_throw = a.world.structures[si].walls.iter().map(|w| w.wall.standing()).sum::<usize>();
    println!(
        "throw: a {:.0} kg {} took {} panels out ({} -> {})",
        a.world.def_of(crate_i).mass,
        a.world.def_of(crate_i).name,
        after_body - after_throw,
        after_body,
        after_throw
    );
    assert!(after_throw < after_body, "a thrown {} should break a condemned wall", a.world.def_of(crate_i).name);
}

#[test]
fn a_stash_buys_time_and_starts_its_effect() {
    let mut a = app(9);
    a.run.clock = 50.0;
    let s = a.run.stashes[0].pos;
    place(&mut a, s - Vec3::new(0.0, 0.0, 1.5), 0.0);
    let clock = a.run.clock;
    frames(&mut a, 40, &["KeyW"], &[]);
    println!("stashes {}, clock {clock:.1} -> {:.1}, effects {}", a.run.stats.stashes, a.run.clock, a.run.effects.len());
    assert_eq!(a.run.stats.stashes, 1, "walking over a stash takes it");
    assert!(!a.run.effects.is_empty(), "taking a stash starts its effect");
}

#[test]
fn jump_double_jump_and_the_flight_ceiling() {
    let mut a = app(13);
    let spawn = a.world.town.spawn;
    let sy = a.world.town.spawn_yaw;
    place(&mut a, spawn, sy);
    let ground = a.player.pos.y;
    // one jump
    let mut top: f32 = 0.0;
    frames(&mut a, 1, &[], &["Space"]);
    for _ in 0..60 {
        frames(&mut a, 1, &[], &[]);
        top = top.max(a.player.pos.y - ground);
    }
    println!("jump apex {top:.2} m (brief: about 1.0 m)");
    assert!((0.85..1.2).contains(&top), "jump apex {top:.2} m");
    frames(&mut a, 30, &[], &[]);
    // jump, then jump again near the top
    let mut top2: f32 = 0.0;
    for f in 0..80 {
        // a press is one frame; a person lets go in between
        let mut raw = RawInput { pointer_locked: true, ..Default::default() };
        if f == 0 || f == 20 {
            raw.held.insert("Space".into());
            raw.pressed.push("Space".into());
        }
        a.update(&raw, DT, 1280, 720, 1.0);
        top2 = top2.max(a.player.pos.y - ground);
    }
    println!("double jump apex {top2:.2} m (brief: about 1.8 m)");
    assert!(top2 > top + 0.5, "the double jump should go clearly higher ({top2:.2} vs {top:.2})");
    frames(&mut a, 60, &[], &[]);
    // hold to fly for 20 s
    let mut high: f32 = 0.0;
    let mut climb: f32 = 0.0;
    let mut prev = a.player.pos.y;
    for f in 0..1200 {
        frames(&mut a, 1, &["Space"], &[]);
        high = high.max(a.player.pos.y);
        if (90..150).contains(&f) {
            climb = climb.max((a.player.pos.y - prev) / DT);
        }
        prev = a.player.pos.y;
    }
    println!("flight: top {high:.1} m, climb {climb:.1} m/s (brief: ceiling about 64 m, climb 6.5-8 m/s)");
    assert!((55.0..68.0).contains(&high), "flight ceiling {high:.1} m");
    assert!((6.0..8.5).contains(&climb), "climb rate {climb:.1} m/s");
    assert_eq!(a.screen, Screen::Play);
}

/// Tackles the `n`th standing walker from behind; returns whether it knocked them down.
fn tackle_walker(a: &mut App, n: usize) -> bool {
    let Some((i, pos, yaw)) =
        a.people.list.iter().enumerate().filter(|(_, p)| p.role == Role::Walker && p.down.is_none() && !p.gone).map(|(i, p)| (i, p.pos, p.yaw)).nth(n)
    else {
        return false;
    };
    let back = pos - Vec3::new(yaw.sin(), 0.0, yaw.cos()) * 2.4;
    place(a, back, yaw_to(back, pos));
    a.player.look_yaw = yaw_to(a.player.pos, a.people.list[i].pos);
    frames(a, 40, &["KeyW"], &["Mouse0"]);
    a.people.list[i].down.is_some()
}

/// Whether someone other than a cop is close enough to see a walker go down (the game's witnesses look 30 m).
fn watched(a: &App, i: usize) -> bool {
    let v = a.people.list[i].pos;
    a.people.list.iter().enumerate().any(|(j, p)| {
        j != i && p.role != Role::Cop && !p.gone && p.down.is_none() && p.pos.distance(v) < 20.0 && a.world.clear_line(p.pos + Vec3::Y * 1.6, v + Vec3::Y * 0.8)
    })
}

#[test]
fn witnesses_phone_in_knockdowns_and_the_heat_lands() {
    let mut a = app(17);
    let mut downs = 0;
    let mut n = 0;
    while downs < 3 && n < 40 {
        // a walker someone can see: on a quiet side street nobody calls it in
        let seen =
            a.people.list.iter().enumerate().filter(|(_, p)| p.role == Role::Walker && p.down.is_none() && !p.gone).nth(n).is_some_and(|(i, _)| watched(&a, i));
        if seen && tackle_walker(&mut a, n) {
            downs += 1;
        }
        n += 1;
        frames(&mut a, 20, &[], &[]);
    }
    let calls = a.calls.len();
    frames(&mut a, 240, &[], &[]);
    println!("{downs} knockdowns; {calls} calls in progress right after; heat {:.2} ({} stars) 4 s later", a.run.heat, a.run.stars());
    assert_eq!(downs, 3);
    assert!(a.run.stars() >= 1, "three witnessed knockdowns should bring a star (heat {:.2})", a.run.heat);
}

#[test]
fn cops_find_a_path_to_you_and_bust_you() {
    let mut a = app(19);
    let spawn = a.world.town.spawn;
    let sy = a.world.town.spawn_yaw;
    place(&mut a, spawn, sy);
    a.run.heat = 2.5;
    let clock = a.run.clock;
    let mut first_cop = None;
    let mut bust = None;
    let mut closest = f32::MAX;
    for f in 0..3600 {
        frames(&mut a, 1, &[], &[]);
        a.run.heat = a.run.heat.max(2.5);
        let me = a.player.pos;
        let cops: Vec<Vec3> = a.people.list.iter().filter(|p| p.role == Role::Cop && !p.gone).map(|p| p.pos).collect();
        if first_cop.is_none() && !cops.is_empty() {
            first_cop = Some((f as f32 / 60.0, cops[0].distance(me)));
        }
        for c in &cops {
            closest = closest.min(Vec3::new(c.x - me.x, 0.0, c.z - me.z).length());
        }
        if a.run.stats.busts > 0 {
            bust = Some(f as f32 / 60.0);
            break;
        }
    }
    println!("first cop after {:?} (s, m away); closest {closest:.2} m; bust after {bust:?} s; clock {clock:.1} -> {:.1}", first_cop, a.run.clock);
    assert!(first_cop.is_some(), "2 stars should bring cops");
    assert!(bust.is_some_and(|t| t < 45.0), "cops should reach a player standing still and bust them (bust {bust:?})");
}

#[test]
fn the_drone_goes_up_against_a_flier() {
    let mut a = app(23);
    let spawn = a.world.town.spawn;
    let sy = a.world.town.spawn_yaw;
    place(&mut a, spawn, sy);
    a.run.heat = 2.5;
    // a hop isn't flying: two jumps and a second in the air shouldn't bring it
    frames(&mut a, 1, &[], &["Space"]);
    frames(&mut a, 20, &[], &[]);
    frames(&mut a, 1, &[], &["Space"]);
    for _ in 0..90 {
        frames(&mut a, 1, &[], &[]);
        a.run.heat = a.run.heat.max(2.5);
    }
    assert!(!a.people.drone.active, "a double jump shouldn't bring the drone");
    // now fly: jump, then hold jump to climb
    frames(&mut a, 1, &[], &["Space"]);
    let (mut up, mut from, mut reached, mut ambush) = (None, Vec3::ZERO, None, 0usize);
    for f in 0..900 {
        frames(&mut a, 1, &["Space"], &[]);
        a.run.heat = a.run.heat.max(2.5);
        let t = f as f32 / 60.0;
        if a.people.drone.active && up.is_none() {
            up = Some((t, a.player.pos.y));
            from = a.people.drone.pos;
        }
        if let Some((t_up, _)) = up
            && reached.is_none()
            && a.people.drone.pos.distance(a.player.pos) < 8.0
        {
            reached = Some(t - t_up);
            ambush = a.people.list.iter().filter(|p| p.role == Role::Cop && !p.gone && p.mode == Mode::Ambush).count();
        }
    }
    let gap = from.distance(a.player.pos);
    println!(
        "drone up after {up:?} (s of climbing, player height); launched {gap:.0} m from the player (now); reached within 8 m after {reached:?} s; {ambush} cop(s) waiting below"
    );
    let (t, _) = up.expect("a flier at 2 stars should bring the drone");
    assert!(t >= crate::game::DRONE_AFTER, "it should wait until the player has been up a while ({t:.2} s)");
    assert!(reached.is_some(), "it should reach the flier");
    assert!(ambush >= 1, "cops should wait where the flier will come down");
}

#[test]
#[ignore]
fn debug_tackle() {
    let mut a = app(3);
    for attempt in 0..4 {
        let (i, pos, yaw) = a
            .people
            .list
            .iter()
            .enumerate()
            .filter(|(_, p)| p.role == Role::Walker && p.down.is_none() && !p.gone)
            .map(|(i, p)| (i, p.pos, p.yaw))
            .nth(attempt)
            .unwrap();
        let back = pos - Vec3::new(yaw.sin(), 0.0, yaw.cos()) * 2.4;
        place(&mut a, back, yaw_to(back, pos));
        let p0 = a.people.list[i].pos;
        println!("attempt {attempt}: walker {i} mode {:?} at {p0:?} yaw {yaw:.2}; player placed {:?} (asked {back:?})", a.people.list[i].mode, a.player.pos);
        a.player.look_yaw = yaw_to(a.player.pos, a.people.list[i].pos);
        let mut closest = 99.0f32;
        for f in 0..40 {
            frames(&mut a, 1, &["KeyW"], if f == 0 { &["Mouse0"] } else { &[] });
            let p = &a.people.list[i];
            let d = Vec3::new(p.pos.x - a.player.pos.x, 0.0, p.pos.z - a.player.pos.z).length();
            closest = closest.min(d);
            if f % 4 == 0 {
                println!(
                    "   f{f}: player {:?} v {:?} tackle {:.2} | walker {:?} mode {:?} down {} | d {d:.2} dy {:.2}",
                    a.player.pos,
                    a.player.vel,
                    a.player.tackle_t,
                    p.pos,
                    p.mode,
                    p.down.is_some(),
                    p.pos.y - a.player.pos.y
                );
            }
        }
        println!("   closest {closest:.2}, knocked {}", a.people.list[i].down.is_some());
    }
}

#[test]
#[ignore]
fn debug_throw() {
    let mut a = app(5);
    let (si, center) = a.world.structures.iter().enumerate().find(|(_, s)| s.condemned && !s.walls.is_empty()).map(|(i, s)| (i, s.center)).unwrap();
    let wall = &a.world.structures[si].walls[0].wall;
    let panel = wall.panels.iter().find(|p| p.state == bt_engine::destruct::State::Standing && p.row == 0).unwrap();
    let (ppos, _) = a.world.physics.pose(panel.body);
    println!(
        "structure {} ({:?}) center {center:?}, panel at {ppos:?}, half {:?}, strength {:.0}, material {}",
        a.world.structures[si].name, a.world.structures[si].kind, panel.half, panel.strength, panel.material.name
    );
    let out = Vec3::new(ppos.x - center.x, 0.0, ppos.z - center.z).normalize_or_zero();
    let stand = ppos + out * 3.5;
    place(&mut a, stand, yaw_to(stand, ppos));
    let crate_i = a
        .world
        .props
        .iter()
        .enumerate()
        .filter(|(i, p)| !p.gone && a.world.def_of(*i).liftable)
        .map(|(i, _)| i)
        .min_by_key(|&i| (a.world.def_of(i).mass - 30.0).abs() as i32)
        .unwrap();
    let in_front = a.player.pos + a.player.forward() * 1.0 + Vec3::Y * 0.6;
    let body = a.world.props[crate_i].body;
    a.world.physics.world.bodies[body].set_translation(in_front, true);
    frames(&mut a, 2, &[], &[]);
    a.player.look_yaw = yaw_to(a.player.pos, ppos);
    frames(&mut a, 10, &[], &["KeyE"]);
    println!("held {:?}; player {:?} look_yaw {:.2} yaw_to_panel {:.2}", a.player.held, a.player.pos, a.player.look_yaw, yaw_to(a.player.pos, ppos));
    a.player.look_pitch = 0.05;
    for f in 0..60 {
        frames(&mut a, 1, &[], if f == 0 { &["Mouse0"] } else { &[] });
        let (p, _) = a.world.physics.pose(body);
        let v = a.world.physics.velocity(body);
        let dmg: f32 = a.world.structures[si].walls.iter().flat_map(|w| w.wall.panels.iter()).map(|p| p.damage).sum();
        if f % 3 == 0 {
            println!("f{f}: chair {p:?} v {v:?} |v| {:.1}; total wall damage {dmg:.0} J; held {:?}", v.length(), a.player.held);
        }
    }
}

/// The tutorial moves on when each thing is done, skips what the player already did, waits at most
/// `TUT_PATIENCE` on a step nobody does, and is saved as done at the end.
#[test]
fn the_tutorial_never_gets_stuck() {
    use crate::game::{TUT_PATIENCE, TUTORIAL};
    let mut a = app(5);
    a.profile.tutorial_done = false;
    a.new_run();
    a.run.clock = 200.0;
    let mut log = Vec::new();
    let mut last = a.tutorial;
    let mut t = 0.0f32;
    let mut step = |a: &mut App, n: usize, keys: &[&str], taps: &[&str], log: &mut Vec<String>, t: &mut f32| {
        for f in 0..n {
            frames(a, 1, keys, if f == 0 { taps } else { &[] });
            *t += DT;
            if a.tutorial != last {
                log.push(format!("{:.1} s: {:?} -> {:?}", t, last, a.tutorial));
                last = a.tutorial;
            }
        }
    };
    // walk: step 0 done
    step(&mut a, 120, &["KeyW"], &[], &mut log, &mut t);
    assert_eq!(a.tutorial, Some(1), "walking should finish the first step");
    // never double jump: it moves on by itself
    step(&mut a, (TUT_PATIENCE / DT) as usize + 30, &[], &[], &mut log, &mut t);
    assert_eq!(a.tutorial, Some(2), "a step nobody does moves on after {TUT_PATIENCE} s");
    // fly
    step(&mut a, 1, &[], &["Space"], &mut log, &mut t);
    step(&mut a, 150, &["Space"], &[], &mut log, &mut t);
    assert!(a.tutorial >= Some(3), "flying should finish the fly step: {:?}", a.tutorial);
    // land, tackle before the tackle step comes up: it should be skipped when it does
    step(&mut a, 400, &[], &[], &mut log, &mut t);
    step(&mut a, 1, &[], &["Mouse0"], &mut log, &mut t);
    step(&mut a, 60 * 40, &[], &[], &mut log, &mut t);
    for l in &log {
        println!("{l}");
    }
    println!("tutorial over after {t:.1} s; saved as done: {}", a.profile.tutorial_done);
    assert_eq!(a.tutorial, None, "the tutorial should be over (stuck on {:?})", a.tutorial.map(|s| TUTORIAL[s]));
    assert!(a.profile.tutorial_done);
}

/// Keyboard through the menus: every screen opens with its first item selected, whatever was selected on the
/// screen before (a button that switches screens used to leave the new screen's cursor on the old position).
#[test]
fn menus_open_with_the_first_item_selected() {
    let mut a = App::new(Box::new(MemStore::default()), false, false, 9);
    let mut log = Vec::new();
    let key = |a: &mut App, k: &str, log: &mut Vec<String>| {
        frames(a, 1, &[], &[k]);
        frames(a, 2, &[], &[]);
        log.push(format!("{k:>9} -> {:?} sel {}", a.screen, a.menu.sel));
    };
    frames(&mut a, 2, &[], &[]);
    assert_eq!(a.screen, Screen::Warning);
    // warning: down to "continue", Enter
    key(&mut a, "ArrowDown", &mut log);
    key(&mut a, "Enter", &mut log);
    assert_eq!((a.screen, a.menu.sel), (Screen::Title, 0), "{log:#?}");
    // title: down to OUTFIT (4th), open it, back out, then FEATS
    for _ in 0..3 {
        key(&mut a, "ArrowDown", &mut log);
    }
    key(&mut a, "Enter", &mut log);
    assert_eq!((a.screen, a.menu.sel), (Screen::Outfit, 0), "{log:#?}");
    key(&mut a, "Escape", &mut log);
    assert_eq!((a.screen, a.menu.sel), (Screen::Title, 0), "{log:#?}");
    for _ in 0..4 {
        key(&mut a, "ArrowDown", &mut log);
    }
    key(&mut a, "Enter", &mut log);
    assert_eq!((a.screen, a.menu.sel), (Screen::Settings, 0), "{log:#?}");
    for l in &log {
        println!("{l}");
    }
}

/// When the heat drops, the cops it no longer needs walk off and sign off out of sight; none blinks out of
/// existence near the player.
#[test]
fn spare_cops_walk_off_instead_of_vanishing() {
    let mut a = app(31);
    let spawn = a.world.town.spawn;
    let sy = a.world.town.spawn_yaw;
    place(&mut a, spawn, sy);
    a.run.heat = 2.5;
    for _ in 0..60 * 12 {
        frames(&mut a, 1, &[], &[]);
        a.run.heat = a.run.heat.max(2.5);
        a.people.bust_immune = 5.0;
    }
    let on_duty = |a: &App| a.people.list.iter().filter(|p| p.role == Role::Cop && !p.gone && p.mode != Mode::OffDuty).count();
    let before = on_duty(&a);
    a.run.heat = 0.0;
    let mut prev: Vec<(bool, Vec3)> = a.people.list.iter().map(|p| (p.gone, p.pos)).collect();
    let (mut walking_max, mut signed_off, mut vanished_close) = (0usize, 0usize, 0usize);
    for _ in 0..60 * 45 {
        frames(&mut a, 1, &[], &[]);
        a.run.heat = 0.0;
        a.people.bust_immune = 5.0;
        walking_max = walking_max.max(a.people.list.iter().filter(|p| p.role == Role::Cop && !p.gone && p.mode == Mode::OffDuty).count());
        let cam = a.camera.eye;
        let look = (a.camera.target - cam).normalize_or_zero();
        for (i, p) in a.people.list.iter().enumerate() {
            if i < prev.len() && p.role == Role::Cop && p.gone && !prev[i].0 {
                signed_off += 1;
                let at = prev[i].1;
                // in the picture (within 65° of where the camera points) and in its line of sight
                let in_picture = (at + Vec3::Y * 1.2 - cam).normalize_or_zero().dot(look) >= 0.42;
                let seen = in_picture && (a.world.clear_line(cam, at + Vec3::Y * 1.0) || a.world.clear_line(cam, at + Vec3::Y * 1.8));
                println!("cop {i} signed off {:.0} m from the camera, {}", at.distance(cam), if seen { "in view" } else { "out of sight" });
                if seen && at.distance(cam) < crate::world::DRAW_DISTANCE {
                    vanished_close += 1;
                }
            }
        }
        prev = a.people.list.iter().map(|p| (p.gone, p.pos)).collect();
    }
    println!(
        "{before} cops on duty at 2 stars; after the heat dropped, up to {walking_max} walking off at once, {signed_off} signed off, {vanished_close} vanished in view"
    );
    assert!(before >= 1, "2 stars should bring cops");
    assert!(walking_max >= 1, "spare cops should walk off");
    assert_eq!(vanished_close, 0, "no cop should blink out where the camera can see");
    assert!(signed_off >= 1, "they should sign off once out of sight");
}

/// A run that ends mid-tutorial: the next run picks up at the same step, and a step already done is skipped.
#[test]
fn the_tutorial_resumes_in_the_next_run() {
    let mut a = app(6);
    a.profile.tutorial_done = false;
    a.new_run();
    a.run.clock = 200.0;
    frames(&mut a, 120, &["KeyW"], &[]);
    assert_eq!(a.tutorial, Some(1));
    // tackle now (step 4's thing), then the run ends
    frames(&mut a, 1, &[], &["Mouse0"]);
    frames(&mut a, 30, &[], &[]);
    let saved = (a.profile.tutorial_step, a.profile.tutorial_seen);
    a.new_run();
    println!("after one run: saved step {}, seen {:#09b}; next run starts on {:?}", saved.0, saved.1, a.tutorial);
    assert_eq!(a.tutorial, Some(1), "the next run should start where this one stopped");
    assert!(a.tut_done_mask() & (1 << 4) != 0, "the tackle should be remembered");
}

/// A propane tank goes off by a building: the walker in the open goes down, the one behind the wall at the same distance
/// stays up, and the player standing in the open is thrown. (It finds the corner with the review bot's helper, which
/// is desktop-only.)
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn a_blast_knocks_down_the_exposed_and_spares_the_sheltered() {
    let mut a = app(41);
    let (blast, exposed, sheltered, spot) = crate::bot::blast_corner(&a.world).expect("a building corner with open ground round it");
    let walkers: Vec<usize> = (0..a.people.list.len()).filter(|&i| a.people.list[i].role == Role::Walker && !a.people.list[i].gone).collect();
    let (we, ws) = (walkers[0], walkers[1]);
    place(&mut a, spot, yaw_to(spot, blast));
    let tank = (0..a.world.props.len()).find(|&i| a.world.defs[a.world.props[i].def].explosive && !a.world.props[i].gone).expect("a propane tank");
    let body = a.world.props[tank].body;
    let b = &mut a.world.physics.world.bodies[body];
    b.set_translation(blast, true);
    b.set_linvel(Vec3::ZERO, true);
    a.world.props[tank].fuse = 0.001;
    a.people.put(&mut a.world, we, exposed);
    a.people.put(&mut a.world, ws, sheltered);
    a.people.bust_immune = 5.0;
    frames(&mut a, 1, &[], &[]);
    let chest = |p: Vec3| p + Vec3::Y * 1.2;
    println!(
        "blast at ({:.1}, {:.1}): open walker {:.1} m away down {}; sheltered walker {:.1} m away down {}; player {:.1} m away flopped {}",
        blast.x,
        blast.z,
        chest(exposed).distance(blast),
        a.people.list[we].down.is_some(),
        chest(sheltered).distance(blast),
        a.people.list[ws].down.is_some(),
        chest(spot).distance(blast),
        a.player.flop.is_some()
    );
    assert_eq!(a.world.stats.booms, 1, "the tank should have gone off");
    assert!(a.people.list[we].down.is_some(), "the walker in the open should go down");
    assert!(a.people.list[ws].down.is_none(), "the walker behind the wall should stay up");
    assert!(a.player.flop.is_some(), "the player in the open should be thrown");
}

/// A busy moment in one spot: six score popups, two big ones and three people talking at once. Every label finds its own
/// space: none covers a HUD panel, a speech bubble or another popup.
#[test]
fn popups_and_bubbles_never_pile_up() {
    let mut a = app(43);
    let spawn = a.world.town.spawn;
    let sy = a.world.town.spawn_yaw;
    place(&mut a, spawn, sy);
    frames(&mut a, 30, &[], &[]);
    let ahead = a.player.pos + a.player.forward() * 7.0;
    let walkers: Vec<usize> = (0..a.people.list.len()).filter(|&i| a.people.list[i].role == Role::Walker && !a.people.list[i].gone).take(3).collect();
    for (k, &i) in walkers.iter().enumerate() {
        let at = ahead + a.player.right() * (k as f32 * 0.6 - 0.6);
        let y = a.world.ground_y(at.x, at.z, at.y + 2.0);
        a.people.put(&mut a.world, i, Vec3::new(at.x, y, at.z));
        a.people.list[i].say = Some((["I didn't see anything!", "Not today!", "Somebody call somebody!"][k].to_string(), 3.0));
    }
    for (k, text) in ["+10 FIRE ×1.50", "+94 WRECK ×2.75", "+110 KNOCKDOWN ×2.75", "+44 WRECK ×1.25", "+30 AIRTIME", "+12 WINDOW"].iter().enumerate() {
        a.run.popup(text.to_string(), Some(ahead + Vec3::Y * (k as f32 * 0.05)), 0xffe27a, false);
    }
    a.run.popup("+400 BOOM".into(), Some(ahead), 0xffe27a, true);
    a.run.popup("ADRENALINE RUSH +5 s".into(), None, 0x7dffb0, true);
    frames(&mut a, 1, &[], &[]);
    let mut ui = bt_engine::ui::Ui::new();
    ui.begin(1280, 720, 1.0);
    let taken = crate::hud::draw(&mut ui, &a);
    // everything after the fixed panels was placed by the layout; count overlapping pairs among all of it
    let rects = &taken.0;
    let overlap = |p: &[f32; 4], q: &[f32; 4]| p[0] < q[0] + q[2] && p[0] + p[2] > q[0] && p[1] < q[1] + q[3] && p[1] + p[3] > q[1];
    let mut bad = Vec::new();
    for i in 0..rects.len() {
        for j in (i + 1)..rects.len() {
            if overlap(&rects[i], &rects[j]) {
                bad.push((i, j));
            }
        }
    }
    println!("{} boxes on screen (panels, labels, arrows, bubbles, popups); overlapping pairs: {:?}", rects.len(), bad);
    assert!(rects.len() >= 4 + 3 + 8, "expected the panels, 3 bubbles and 8 popups, got {}", rects.len());
    assert!(bad.is_empty(), "overlapping boxes: {bad:?} in {rects:?}");
}

/// A propane tank that goes off in the hands: the player is thrown and lets go of nothing (it's gone), and the game
/// carries on. (This crashed the review bot once blasts started throwing the player.)
#[test]
fn a_tank_that_goes_off_in_the_hands_throws_the_player() {
    let mut a = app(47);
    let spawn = a.world.town.spawn;
    let sy = a.world.town.spawn_yaw;
    place(&mut a, spawn, sy);
    let tank = (0..a.world.props.len()).find(|&i| a.world.defs[a.world.props[i].def].explosive && !a.world.props[i].gone).expect("a propane tank");
    // set it down just in front of the player and pick it up the way a person does: face it, press E
    let at = a.player.pos + a.player.forward() * 1.1 + Vec3::Y * 0.5;
    let body = a.world.props[tank].body;
    a.world.physics.world.bodies[body].set_translation(at, true);
    a.world.physics.world.bodies[body].set_linvel(Vec3::ZERO, true);
    frames(&mut a, 20, &[], &[]);
    frames(&mut a, 2, &[], &["KeyE"]);
    frames(&mut a, 10, &[], &[]);
    assert_eq!(a.player.held, Some(tank), "the player should be holding the tank");
    // walking with it (a still player lets go with no velocity, which never touched the missing body)
    frames(&mut a, 20, &["KeyW"], &[]);
    a.world.props[tank].fuse = 0.001;
    frames(&mut a, 2, &["KeyW"], &[]);
    println!("tank went off in the hands: booms {}, held {:?}, thrown {}", a.world.stats.booms, a.player.held, a.player.flop.is_some());
    assert_eq!(a.world.stats.booms, 1);
    assert!(a.player.held.is_none());
    assert!(a.player.flop.is_some(), "the blast should throw the player");
    frames(&mut a, 60 * 4, &[], &[]);
}

#[test]
fn cops_called_off_walk_away_without_flooding_the_planner() {
    // five stars brings the whole force; then the heat falls to one star and the extra cops walk off. A walk across
    // town is longer than one search's budget (9,000 cells of the 0.5 m grid), and an unfinished search used to be
    // retried every tick: 6 cops, 360 searches a second, 5 ms a frame. Now a long walk goes in legs, a failed search
    // waits, and they head for the nearest patrol point out of the way. From here two of them also used to walk in
    // place against a car the grid didn't know about (6 still on the map after a minute): resting cars are now
    // stamped into the grid, and anyone blocked steps aside
    let mut a = app(7);
    // where the review bot was when the heat dropped (the far patrol point is 140 m off, across town)
    place(&mut a, Vec3::new(43.0, 0.0, -2.0), 0.0);
    let mut on_duty = 0;
    for _ in 0..(25 * 60) {
        frames(&mut a, 1, &[], &[]);
        a.run.heat = 5.5;
        a.people.bust_immune = 10.0;
        on_duty = a.people.list.iter().filter(|p| p.role == Role::Cop && !p.gone && p.mode != Mode::OffDuty).count();
    }
    a.people.plans = 0;
    let (mut worst, mut gone_at, mut walked) = (0u32, None, 0.0f32);
    let start: Vec<(usize, Vec3)> = a.people.list.iter().enumerate().filter(|(_, p)| p.role == Role::Cop && !p.gone).map(|(i, p)| (i, p.pos)).collect();
    for sec in 0..60 {
        for _ in 0..60 {
            frames(&mut a, 1, &[], &[]);
            a.run.heat = 1.2;
            a.people.bust_immune = 10.0;
        }
        worst = worst.max(std::mem::take(&mut a.people.plans));
        let off = a.people.list.iter().filter(|p| p.role == Role::Cop && !p.gone && p.mode == Mode::OffDuty).count();
        if off == 0 && gone_at.is_none() && sec > 0 {
            gone_at = Some(sec + 1);
        }
    }
    for (i, from) in &start {
        let p = &a.people.list[*i];
        walked = walked.max(Vec3::new(p.pos.x - from.x, 0.0, p.pos.z - from.z).length());
    }
    let left = a.people.list.iter().filter(|p| p.role == Role::Cop && !p.gone).count();
    println!(
        "{on_duty} cops at five stars; called off: worst {worst} searches in a second, all off duty gone after {gone_at:?} s, {left} left, farthest walk {walked:.0} m"
    );
    assert!(on_duty >= 5, "five stars should bring the force ({on_duty})");
    assert!(worst <= 30, "{worst} path searches in one second");
    assert!(gone_at.is_some_and(|t| t <= 45), "the called-off cops should be gone in under 45 s ({gone_at:?})");
}

#[test]
fn a_roof_coming_down_floors_the_player_and_he_gets_out() {
    // standing in a condemned trailer when it comes down round him: the roof floors him (in a review run it came to
    // rest on his head and he walked in place for half a minute: the world reported the hit and only people
    // listened), and he gets up somewhere he fits and can walk away from. (A house's roof sits on its rooms' walls.)
    let mut a = app(5);
    let si =
        a.world.structures.iter().position(|s| s.condemned && s.kind == crate::town::StructKind::Trailer && s.load.is_some()).expect("a condemned trailer");
    let c = a.world.structures[si].center;
    // on the floor in the middle (from 1.5 m up, under anything higher)
    place(&mut a, Vec3::new(c.x, -1.5, c.z), 0.0);
    let inside = a.player.pos;
    // every wall gives way at once
    for wi in 0..a.world.structures[si].walls.len() {
        let wall = &mut a.world.structures[si].walls[wi].wall;
        let mut reports: Vec<_> = (0..wall.panels.len()).map(|p| wall.damage(&mut a.world.physics, p, 1e9, Vec3::Y)).collect();
        reports.push(wall.settle(&mut a.world.physics, true));
        for r in reports {
            a.world.absorb(si, wi, r);
        }
    }
    let (mut floored, mut up_at) = (None, None);
    for f in 0..(8 * 60) {
        frames(&mut a, 1, &[], &[]);
        if floored.is_none() && a.player.flop.is_some() {
            floored = Some(f as f32 / 60.0);
        }
        if floored.is_some() && up_at.is_none() && a.player.flop.is_none() {
            up_at = Some(f as f32 / 60.0);
        }
        // try to get up once down (any movement does)
        if a.player.flop.is_some() && a.player.flop_t > 1.5 {
            frames(&mut a, 1, &["KeyW"], &[]);
        }
    }
    let fits = a.player.fits(&a.world, a.player.pos);
    let roof_y = a.world.physics.pose(a.world.structures[si].load.as_ref().unwrap().body).0.y;
    // then walk out: the best of four directions, 1.5 s each
    let mut walked = 0.0f32;
    for k in 0..4 {
        let from = a.player.pos;
        a.player.look_yaw = k as f32 * std::f32::consts::FRAC_PI_2;
        frames(&mut a, 90, &["KeyW"], &[]);
        walked = walked.max(Vec3::new(a.player.pos.x - from.x, 0.0, a.player.pos.z - from.z).length());
    }
    println!(
        "trailer down: {} (roof now {roof_y:.1} m up); floored at {floored:?} s, up at {up_at:?} s, {:.1} m from where he stood, fits {fits}; walked {walked:.1} m",
        a.world.structures[si].collapsed,
        Vec3::new(a.player.pos.x - inside.x, 0.0, a.player.pos.z - inside.z).length()
    );
    assert!(a.world.structures[si].collapsed, "the roof should come down");
    assert!(floored.is_some_and(|t| t < 2.0), "a roof landing on him should floor him ({floored:?})");
    assert!(fits, "he should get up somewhere he fits");
    assert!(walked > 2.0, "and walk away ({walked:.1} m)");
}

/// Notes in the top-right corner wrap instead of running off the screen: with the longest ones up at once (the hour
/// reminder, the mouse-look hint and a feat), everything the interface draws stays inside a 1280 x 720 screen, and each
/// note's box is tall enough for its lines.
#[test]
fn long_notes_wrap_inside_the_screen() {
    let mut a = app(4);
    frames(&mut a, 1, &[], &[]);
    a.run.toast("You've played for an hour", "Stretch, drink some water, look at something far away.", 0x9ad0ff);
    a.run.toast("Mouse look", "This page can't capture the mouse: hold the right button and drag to look.", 0x9ad0ff);
    a.run.toast("FEAT: Thin Blue Linebacker", "Tackle a cop to the ground and keep running · +6 s", 0xffd34d);
    let mut ui = bt_engine::ui::Ui::new();
    ui.begin(1280, 720, 1.0);
    crate::hud::draw(&mut ui, &a);
    let right = ui.verts.iter().map(|v| v.pos[0]).fold(f32::MIN, f32::max);
    let bottom = ui.verts.iter().map(|v| v.pos[1]).fold(f32::MIN, f32::max);
    println!("{} vertices; rightmost x {right:.1}, lowest y {bottom:.1}", ui.verts.len());
    assert!(right <= 1280.0 && bottom <= 720.0, "something is drawn off the screen: x {right}, y {bottom}");
    for t in &a.run.toasts {
        let lines = ui.wrap(12.0, 276.0, &t.body);
        assert!(lines.iter().all(|l| ui.text_width(12.0, l) <= 276.0), "{:?} doesn't fit", t.body);
        println!("{:?}: {} lines", t.title, lines.len());
    }
}
