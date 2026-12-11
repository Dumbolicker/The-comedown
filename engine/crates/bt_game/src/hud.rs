//! The heads-up display: the clock, heat, chaos and combo, dollas, active effects, stash arrows, popups, feats,
//! speech bubbles, prompts, the tutorial and the touch buttons.

use std::f32::consts::PI;

use bt_engine::physics::Vec3;
use bt_engine::ui::{Align, Rgba, Ui};

use crate::game::{App, Device, TUTORIAL};
use crate::input::TouchButton;
use crate::run::{Fx, SUBS};

pub const YELLOW: Rgba = Rgba::hex(0xffd34d);
pub const RED: Rgba = Rgba::hex(0xff5a5a);
pub const INK: Rgba = Rgba::hexa(0x0d0f14, 190);

fn hex(c: u32) -> Rgba {
    Rgba::hex(c)
}

fn commas(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// A five-pointed star (filled or outline) centred at (x, y).
pub fn star(ui: &mut Ui, x: f32, y: f32, r: f32, filled: bool, c: Rgba) {
    let pts: Vec<[f32; 2]> = (0..10)
        .map(|k| {
            let a = -PI / 2.0 + k as f32 * PI / 5.0;
            let rr = if k % 2 == 0 { r } else { r * 0.45 };
            [x + a.cos() * rr, y + a.sin() * rr]
        })
        .collect();
    if filled {
        for k in 0..10 {
            ui.tri([x, y], pts[k], pts[(k + 1) % 10], c);
        }
    } else {
        for k in 0..10 {
            ui.line(pts[k], pts[(k + 1) % 10], 1.6, c);
        }
    }
}

pub fn draw(ui: &mut Ui, app: &App) {
    let (w, h) = (ui.w(), ui.h());
    let r = &app.run;
    let t = app.time;
    let compact = w < 700.0;

    // the clock
    let shaking = r.clock < 8.0;
    let jx = if shaking { (t * 43.0).sin() * 2.5 } else { 0.0 };
    let clock_c = if shaking {
        if (t * 6.0).sin() > 0.0 { RED } else { hex(0xffb0b0) }
    } else if r.overamped() {
        hex(0xffa040)
    } else {
        Rgba::WHITE
    };
    let size = if compact { 40.0 } else { 56.0 };
    ui.rect(w * 0.5 - 92.0, 8.0, 184.0, size + 26.0, INK);
    ui.text_shadow(w * 0.5 + jx, 10.0, size, clock_c, &format!("{:.1}", r.clock), Align::Center);
    let status = if r.laced > 0.0 {
        "FOLDED"
    } else if r.comedown > 0.0 {
        "COMEDOWN"
    } else if r.overamped() {
        "OVERAMPED ×1.6 DRAIN"
    } else if r.shakes() {
        "THE SHAKES"
    } else {
        "SECONDS LEFT"
    };
    ui.text(w * 0.5, 12.0 + size, 12.0, hex(0xc8ccd4), status, Align::Center);

    // effects under the clock
    let mut ey = 22.0 + size + 12.0;
    for a in &r.effects {
        let sub = &SUBS[a.sub];
        let bw = 220.0;
        let x = w * 0.5 - bw * 0.5;
        ui.rect(x, ey, bw, 22.0, INK);
        let frac = (a.left / a.total).clamp(0.0, 1.0);
        let mut c = hex(sub.color);
        c.3 = 120;
        ui.rect(x, ey, bw * frac, 22.0, c);
        let name = if r.has(Fx::Kalei) && sub.fx != Fx::Kalei { SUBS[r.kalei_names[a.sub]].label } else { sub.label };
        ui.text_shadow(x + 8.0, ey + 3.0, 14.0, Rgba::WHITE, name, Align::Left);
        ui.text(x + bw - 8.0, ey + 4.0, 13.0, hex(0xdddddd), &format!("{:.0}s", a.left), Align::Right);
        ey += 26.0;
    }

    // heat
    let stars = r.stars();
    ui.rect(10.0, 10.0, 5.0 * 30.0 + 16.0, 52.0, INK);
    ui.text(18.0, 13.0, 11.0, hex(0xc8ccd4), "HEAT", Align::Left);
    for k in 0..5 {
        let lit = (k as u32) < stars;
        let pulse = if lit && app.seen { 1.0 + 0.12 * (t * 8.0).sin() } else { 1.0 };
        star(ui, 26.0 + k as f32 * 30.0, 42.0, 11.0 * pulse, lit, if lit { RED } else { hex(0x8a8f99) });
    }
    let frac = r.heat.fract();
    if stars < 5 {
        ui.rect(18.0, 57.0, 150.0 * frac, 3.0, hex(0xff8080));
    }
    if app.people.drone.active && app.people.drone.crashed.is_none() {
        ui.text_shadow(18.0, 68.0, 13.0, hex(0x9ad0ff), "DRONE OVERHEAD · heat holds while you fly", Align::Left);
    }

    // chaos, combo, dollas
    let rx = w - 14.0;
    ui.rect(w - 230.0, 10.0, 220.0, 84.0, INK);
    ui.text(rx - 4.0, 13.0, 11.0, hex(0xc8ccd4), "CHAOS", Align::Right);
    ui.text_shadow(rx - 4.0, 26.0, 30.0, YELLOW, &commas(r.points), Align::Right);
    if r.chain > 1 {
        ui.text_shadow(w - 222.0, 30.0, 22.0, hex(0xffa040), &format!("×{:.2}", r.mult()), Align::Left);
        ui.rect(w - 222.0, 58.0, 70.0 * (r.combo_t / 3.0).clamp(0.0, 1.0), 3.0, hex(0xffa040));
    }
    ui.text_shadow(rx - 4.0, 66.0, 20.0, hex(0x7dffb0), &format!("Ð {}", commas(r.dollas() as u64)), Align::Right);

    // stash arrows and labels
    let me = app.player.pos;
    for s in &r.stashes {
        let sub = &SUBS[s.sub];
        let col = if s.golden { hex(0xffcf3a) } else { hex(sub.color) };
        let name = if r.has(Fx::Kalei) { SUBS[r.kalei_names[s.sub]].name } else { sub.name };
        let d = s.pos.distance(me);
        match app.project(s.pos + Vec3::Y * 0.8) {
            Some((x, y)) if x > 0.0 && x < w && y > 0.0 && y < h => {
                if d < 45.0 {
                    let label = format!("{}{name} · {:.0} m", if s.golden { "GOLDEN " } else { "" }, d);
                    let tw = ui.text_width(13.0, &label);
                    ui.rect(x - tw * 0.5 - 6.0, y - 22.0, tw + 12.0, 20.0, INK);
                    ui.text(x, y - 20.0, 13.0, col, &label, Align::Center);
                }
            }
            proj => {
                // off screen: an arrow on the edge, pointing the way
                let (sx, sy) = match proj {
                    Some((x, y)) => (x - w * 0.5, y - h * 0.5),
                    None => {
                        let fwd = app.player.forward();
                        let right = app.player.right();
                        let to = s.pos - me;
                        (-to.dot(right) * -1.0 * 1000.0, -to.dot(fwd).abs() * 1000.0 + 1.0)
                    }
                };
                let len = (sx * sx + sy * sy).sqrt().max(1.0);
                let (nx, ny) = (sx / len, sy / len);
                let m = 40.0;
                let k = ((w * 0.5 - m) / nx.abs().max(1e-3)).min((h * 0.5 - m) / ny.abs().max(1e-3));
                let (ax, ay) = (w * 0.5 + nx * k, h * 0.5 + ny * k);
                let tip = [ax + nx * 14.0, ay + ny * 14.0];
                let l = [ax - ny * 9.0, ay + nx * 9.0];
                let rr = [ax + ny * 9.0, ay - nx * 9.0];
                ui.tri(tip, l, rr, col);
                if d < 140.0 {
                    ui.text_shadow(ax - nx * 16.0, ay - ny * 16.0 - 7.0, 12.0, col, &format!("{:.0}m", d), Align::Center);
                }
            }
        }
    }

    // speech bubbles
    for p in &app.people.list {
        let Some((line, life)) = &p.say else { continue };
        if p.gone || p.pos.distance(app.cam_eye) > 32.0 {
            continue;
        }
        let head = match &p.down {
            Some(d) => d.ragdoll.center(&app.world.physics) + Vec3::Y * 0.8,
            None => p.pos + Vec3::Y * 2.05,
        };
        if let Some((x, y)) = app.project(head) {
            let a = (life * 3.0).clamp(0.0, 1.0);
            let tw = ui.text_width(14.0, line);
            ui.rect(x - tw * 0.5 - 8.0, y - 26.0, tw + 16.0, 24.0, Rgba(250, 250, 245, (235.0 * a) as u8));
            ui.tri([x - 6.0, y - 2.0], [x + 6.0, y - 2.0], [x, y + 6.0], Rgba(250, 250, 245, (235.0 * a) as u8));
            ui.text(x, y - 22.0, 14.0, Rgba(20, 20, 24, (255.0 * a) as u8), line, Align::Center);
        }
    }

    // popups: world-anchored ones float up from where it happened; the rest stack in the middle
    let mut stack_y = h * 0.3;
    for pp in &r.popups {
        let age = 1.0 - pp.t / if pp.big { 2.2 } else { 1.4 };
        let a = (pp.t * 2.5).clamp(0.0, 1.0);
        let mut c = hex(pp.color);
        c.3 = (255.0 * a) as u8;
        let size = if pp.big { 26.0 } else { 17.0 };
        match pp.at.and_then(|p| app.project(p + Vec3::Y * (1.5 + age * 1.2))) {
            Some((x, y)) if !pp.big => {
                ui.text_shadow(x, y, size, c, &pp.text, Align::Center);
            }
            _ => {
                ui.text_shadow(w * 0.5, stack_y, size, c, &pp.text, Align::Center);
                stack_y += size + 6.0;
            }
        }
    }

    // feats and notes
    let mut ty = 104.0;
    for toast in &r.toasts {
        let a = (toast.t * 2.0).clamp(0.0, 1.0);
        let tw = 300.0;
        let x = w - tw - 12.0;
        ui.rect(x, ty, tw, 52.0, Rgba(13, 15, 20, (210.0 * a) as u8));
        ui.rect(x, ty, 4.0, 52.0, hex(toast.color));
        ui.text(x + 12.0, ty + 6.0, 15.0, Rgba(255, 255, 255, (255.0 * a) as u8), &toast.title, Align::Left);
        ui.text(x + 12.0, ty + 28.0, 12.0, Rgba(210, 214, 220, (255.0 * a) as u8), &toast.body, Align::Left);
        ty += 58.0;
    }

    // busted
    if r.busted_t > 0.0 {
        let a = (r.busted_t / 2.5).clamp(0.0, 1.0);
        ui.text_shadow(w * 0.5, h * 0.42, 64.0, Rgba(255, 70, 70, (255.0 * a) as u8), "BUSTED", Align::Center);
    }

    // crosshair: first person, or holding something
    if app.player.first_person || app.player.held.is_some() {
        let (cx, cy) = (w * 0.5, h * 0.5);
        ui.circle(cx, cy, 3.0, 0.0, Rgba(255, 255, 255, 200));
        ui.circle(cx, cy, 9.0, 7.5, Rgba(255, 255, 255, 120));
    }

    // the context prompt and the tutorial
    let mut by = h - 64.0;
    if let Some(step) = app.tutorial {
        let text = TUTORIAL[step];
        let tw = ui.text_width(18.0, text).min(w - 40.0);
        ui.rect(w * 0.5 - tw * 0.5 - 14.0, by - 52.0, tw + 28.0, 36.0, Rgba(255, 211, 77, 230));
        ui.text(w * 0.5, by - 44.0, 18.0, Rgba(20, 20, 24, 255), text, Align::Center);
    }
    if let Some(p) = &app.prompt {
        let tw = ui.text_width(16.0, p);
        ui.rect(w * 0.5 - tw * 0.5 - 10.0, by, tw + 20.0, 28.0, INK);
        ui.text(w * 0.5, by + 5.0, 16.0, Rgba::WHITE, p, Align::Center);
        by -= 34.0;
    }
    let _ = by;

    // the run's frame-time readout (small, bottom left)
    ui.text(10.0, h - 18.0, 11.0, Rgba(255, 255, 255, 110), &format!("{:.0} fps", app.fps), Align::Left);

    // touch controls
    if app.touch.enabled && app.device == Device::Touch {
        for b in TouchButton::ALL {
            let (x, y, rad) = b.place(w, h);
            let held = app.touch.held(b);
            ui.circle(x, y, rad, 0.0, Rgba(20, 22, 28, if held { 200 } else { 120 }));
            ui.circle(x, y, rad, rad - 2.0, Rgba(255, 255, 255, 150));
            ui.text(x, y - 7.0, 12.0, Rgba::WHITE, b.label(), Align::Center);
        }
        if let Some((o, c)) = app.touch.stick() {
            ui.circle(o.0, o.1, 56.0, 54.0, Rgba(255, 255, 255, 120));
            ui.circle(c.0, c.1, 22.0, 0.0, Rgba(255, 255, 255, 150));
        }
    }
}
