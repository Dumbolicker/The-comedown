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

pub fn commas(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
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

/// Screen space already used (x, y, w, h), so arrows, bubbles and popups can find a free spot instead of piling up.
#[derive(Default)]
pub struct Taken(pub Vec<[f32; 4]>);

impl Taken {
    pub fn hits(&self, r: [f32; 4]) -> bool {
        self.0.iter().any(|o| r[0] < o[0] + o[2] && r[0] + r[2] > o[0] && r[1] < o[1] + o[3] && r[1] + r[3] > o[1])
    }

    pub fn add(&mut self, r: [f32; 4]) {
        self.0.push(r);
    }

    /// A free spot for a `bw` x `bh` box with its top-left at (x, y), moving by (dx, dy) each try; the first spot if
    /// none of `tries` is free.
    pub fn find(&self, x: f32, y: f32, bw: f32, bh: f32, dx: f32, dy: f32, tries: usize) -> (f32, f32) {
        for k in 0..tries {
            let (tx, ty) = (x + dx * k as f32, y + dy * k as f32);
            if !self.hits([tx, ty, bw, bh]) {
                return (tx, ty);
            }
        }
        (x, y)
    }

    /// The nearest free spot for a `bw` x `bh` box with its top-left at (x, y), on screen (`sw` x `sh`): along `dy`
    /// first (one box height a step), then the other way, then in the columns either side. The first spot if it's all
    /// full.
    pub fn near(&self, x: f32, y: f32, bw: f32, bh: f32, dy: f32, sw: f32, sh: f32) -> (f32, f32) {
        let step = (bh + 2.0) * dy.signum();
        let fits = |tx: f32, ty: f32| tx >= 0.0 && ty >= 0.0 && tx + bw <= sw && ty + bh <= sh && !self.hits([tx, ty, bw, bh]);
        for col in [0.0f32, -1.0, 1.0, -2.0, 2.0] {
            let tx = x + col * (bw * 0.5 + 12.0);
            for k in 0..10 {
                let ty = y + step * k as f32;
                if fits(tx, ty) {
                    return (tx, ty);
                }
            }
            for k in 1..6 {
                let ty = y - step * k as f32;
                if fits(tx, ty) {
                    return (tx, ty);
                }
            }
        }
        (x, y)
    }
}

/// Draws the HUD; returns the screen space it used, in order (panels, labels, arrows, bubbles, popups).
pub fn draw(ui: &mut Ui, app: &App) -> Taken {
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
    let mut taken = Taken::default();
    let size = if compact { 40.0 } else { 56.0 };
    ui.rect(w * 0.5 - 92.0, 8.0, 184.0, size + 26.0, INK);
    taken.add([w * 0.5 - 92.0, 8.0, 184.0, size + 26.0]);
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
        taken.add([x, ey, bw, 22.0]);
        ey += 26.0;
    }

    // heat
    let stars = r.stars();
    ui.rect(10.0, 10.0, 5.0 * 30.0 + 16.0, 52.0, INK);
    taken.add([10.0, 10.0, 5.0 * 30.0 + 16.0, 52.0]);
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
        let note = "DRONE OVERHEAD · heat holds while you fly";
        ui.text_shadow(18.0, 68.0, 13.0, hex(0x9ad0ff), note, Align::Left);
        taken.add([14.0, 66.0, ui.text_width(13.0, note) + 8.0, 18.0]);
    }

    // chaos, combo, dollas
    let rx = w - 14.0;
    ui.rect(w - 230.0, 10.0, 220.0, 84.0, INK);
    taken.add([w - 230.0, 10.0, 220.0, 84.0]);
    // feats and notes go down the right under the chaos panel (drawn later, kept clear now); a long note wraps, and its
    // box grows to fit
    let toast_h: Vec<f32> = r.toasts.iter().map(|t| 36.0 + ui.paragraph_height(12.0, 276.0, &t.body)).collect();
    taken.add([w - 312.0, 104.0, 300.0, toast_h.iter().map(|h| h + 6.0).sum()]);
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
                    // under a panel: drop below it
                    let (lx, ly) = taken.find(x - tw * 0.5 - 6.0, y - 22.0, tw + 12.0, 20.0, 0.0, 12.0, 12);
                    ui.rect(lx, ly, tw + 12.0, 20.0, INK);
                    ui.text(lx + tw * 0.5 + 6.0, ly + 2.0, 13.0, col, &label, Align::Center);
                    taken.add([lx, ly, tw + 12.0, 20.0]);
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
                let mut k = ((w * 0.5 - m) / nx.abs().max(1e-3)).min((h * 0.5 - m) / ny.abs().max(1e-3));
                // on a panel or another arrow: slide in along the same line until it's clear, so it still points true
                let b = 24.0;
                while k > 80.0 && taken.hits([w * 0.5 + nx * k - b, h * 0.5 + ny * k - b, b * 2.0, b * 2.0]) {
                    k -= 8.0;
                }
                let (ax, ay) = (w * 0.5 + nx * k, h * 0.5 + ny * k);
                taken.add([ax - b, ay - b, b * 2.0, b * 2.0]);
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
            let paper = Rgba(250, 250, 245, (235.0 * a) as u8);
            // two people talking at once: the second bubble goes up above the first, with its tail stretched to its head
            let (bx, by) = taken.near(x - tw * 0.5 - 8.0, y - 32.0, tw + 16.0, 32.0, -1.0, w, h);
            let cx = bx + tw * 0.5 + 8.0;
            ui.rect(bx, by, tw + 16.0, 24.0, paper);
            if (by - (y - 32.0)).abs() > 1.0 || (cx - x).abs() > 1.0 {
                ui.line([cx, by + 24.0], [x, y + 6.0], 2.0, paper);
            }
            ui.tri([cx - 6.0, by + 24.0], [cx + 6.0, by + 24.0], [cx, by + 32.0], paper);
            ui.text(cx, by + 4.0, 14.0, Rgba(20, 20, 24, (255.0 * a) as u8), line, Align::Center);
            taken.add([bx, by, tw + 16.0, 32.0]);
        }
    }

    // BUSTED (drawn further down) takes the middle of the screen while it shows: keep the popups off it
    if r.busted_t > 0.0 {
        taken.add([w * 0.5 - 190.0, h * 0.42 - 4.0, 380.0, 76.0]);
    }

    // popups: small world-anchored ones float up from where it happened, newest first, so the latest lands on the spot
    // and older ones give way above it; the rest stack down the middle, oldest on top so lines don't jump. None covers
    // a panel, a bubble or another popup.
    let anchored = |pp: &crate::run::Popup| -> Option<(f32, f32)> {
        let age = 1.0 - pp.t / if pp.big { 2.2 } else { 1.4 };
        if pp.big { None } else { pp.at.and_then(|p| app.project(p + Vec3::Y * (1.5 + age * 1.2))) }
    };
    let order: Vec<&crate::run::Popup> =
        r.popups.iter().rev().filter(|pp| anchored(pp).is_some()).chain(r.popups.iter().filter(|pp| anchored(pp).is_none())).collect();
    for pp in order {
        let a = (pp.t * 2.5).clamp(0.0, 1.0);
        let mut c = hex(pp.color);
        c.3 = (255.0 * a) as u8;
        let size = if pp.big { 26.0 } else { 17.0 };
        let tw = ui.text_width(size, &pp.text) + 8.0;
        let lh = size * 1.25;
        let (x, y, dy) = match anchored(pp) {
            Some((x, y)) => (x, y, -lh),
            None => (w * 0.5, h * 0.3, lh),
        };
        let (px, py) = taken.near(x - tw * 0.5, y, tw, lh, dy, w, h);
        ui.text_shadow(px + tw * 0.5, py, size, c, &pp.text, Align::Center);
        taken.add([px, py, tw, lh]);
    }

    // feats and notes
    let mut ty = 104.0;
    for (toast, &th) in r.toasts.iter().zip(&toast_h) {
        let a = (toast.t * 2.0).clamp(0.0, 1.0);
        let tw = 300.0;
        let x = w - tw - 12.0;
        ui.rect(x, ty, tw, th, Rgba(13, 15, 20, (210.0 * a) as u8));
        ui.rect(x, ty, 4.0, th, hex(toast.color));
        ui.text(x + 12.0, ty + 6.0, 15.0, Rgba(255, 255, 255, (255.0 * a) as u8), &toast.title, Align::Left);
        ui.paragraph(x + 12.0, ty + 28.0, 12.0, 276.0, Rgba(210, 214, 220, (255.0 * a) as u8), &toast.body, Align::Left);
        ty += th + 6.0;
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
    taken
}
