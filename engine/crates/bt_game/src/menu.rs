//! Menus: the first-launch warning, the title, pause, settings (graphics, audio, controls with rebinding,
//! accessibility), results, feats (hidden until earned), the outfit and the day's challenges. Every screen works
//! with the keyboard, a pad, the mouse and touch.

use bt_engine::ui::{Align, Rgba, Ui};

use crate::game::{App, Screen};
use crate::hud::{INK, YELLOW, star};
use crate::input::{Action, MenuNav, key_name};
use crate::player::{ITEMS, OUTFIT_PANTS, OUTFIT_SHIRTS, OUTFIT_SKINS};
use crate::run::{DAILY_POOL, FEATS, dailies};
use crate::settings::{GRASS, Preset, SHAFTS, TEXTURES};
use bt_engine::grade::Look;

#[derive(Clone, Debug, Default)]
pub struct MenuState {
    pub sel: usize,
    pub count: usize,
    pub tab: usize,
    /// Waiting for a key for this action and slot.
    pub capture: Option<(Action, usize)>,
    pub scroll: f32,
    /// Where the pointer was last frame; kept across screens so a resting mouse doesn't pick a button.
    pub(crate) last_pointer: Option<(f32, f32)>,
}

impl MenuState {
    /// A new screen's state that remembers where the pointer rests (so it doesn't select whatever is under it).
    pub fn fresh(&self) -> MenuState {
        MenuState { last_pointer: self.last_pointer, ..Default::default() }
    }
}

/// One frame of an immediate-mode menu: widgets register in order and the selection moves among them.
struct M<'a> {
    ui: &'a mut Ui,
    nav: &'a MenuNav,
    sel: usize,
    n: usize,
    hover_moved: bool,
    clicked: bool,
    moved: bool,
}

impl<'a> M<'a> {
    fn hit(&self, x: f32, y: f32, w: f32, h: f32, p: Option<(f32, f32)>) -> bool {
        p.is_some_and(|(px, py)| px >= x && px <= x + w && py >= y && py <= y + h)
    }

    /// Registers a widget's rectangle; returns (selected, activated).
    fn item(&mut self, x: f32, y: f32, w: f32, h: f32) -> (bool, bool) {
        let i = self.n;
        self.n += 1;
        if self.hover_moved && self.hit(x, y, w, h, self.nav.pointer) && self.sel != i {
            self.sel = i;
            self.moved = true;
        }
        let mut act = false;
        if self.hit(x, y, w, h, self.nav.click) {
            self.sel = i;
            act = true;
            self.clicked = true;
        }
        let selected = self.sel == i;
        if selected && self.nav.select {
            act = true;
        }
        (selected, act)
    }

    fn panel(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.ui.rect(x, y, w, h, Rgba(13, 15, 20, 225));
        self.ui.rect(x, y, w, 3.0, YELLOW);
    }

    fn button(&mut self, x: f32, y: f32, w: f32, h: f32, label: &str) -> bool {
        let (s, a) = self.item(x, y, w, h);
        self.ui.rect(x, y, w, h, if s { YELLOW } else { Rgba(255, 255, 255, 28) });
        self.ui.text(x + w * 0.5, y + h * 0.5 - 10.0, 19.0, if s { Rgba(20, 20, 24, 255) } else { Rgba::WHITE }, label, Align::Center);
        a
    }

    /// A row with a label and a value the left/right keys (or a click) change. Returns -1, 0 or +1.
    fn row(&mut self, x: f32, y: f32, w: f32, label: &str, value: &str) -> i32 {
        let h = 34.0;
        let (s, a) = self.item(x, y, w, h);
        self.ui.rect(x, y, w, h, if s { Rgba(255, 211, 77, 60) } else { Rgba(255, 255, 255, 14) });
        if s {
            self.ui.rect(x, y, 4.0, h, YELLOW);
        }
        self.ui.text(x + 14.0, y + 8.0, 16.0, Rgba::WHITE, label, Align::Left);
        self.ui.text(x + w - 40.0, y + 8.0, 16.0, if s { YELLOW } else { Rgba(220, 224, 230, 255) }, value, Align::Right);
        if s {
            self.ui.text(x + w - 14.0, y + 8.0, 16.0, YELLOW, "›", Align::Right);
            let vw = self.ui_text_w(value);
            self.ui.text(x + w - 46.0 - vw, y + 8.0, 16.0, YELLOW, "‹", Align::Right);
        }
        let mut d = 0;
        if s && self.nav.left {
            d = -1;
        }
        if s && (self.nav.right || (a && !self.clicked)) {
            d = 1;
        }
        if a && self.clicked {
            // click on the left half lowers, the right half raises
            if let Some((px, _)) = self.nav.click {
                d = if px < x + w * 0.5 { -1 } else { 1 };
            }
        }
        d
    }

    fn ui_text_w(&mut self, s: &str) -> f32 {
        self.ui.text_width(16.0, s)
    }
}

/// A list taller than the space it has scrolls to keep the selected row, and the one after it, in view.
struct Scroll {
    first: usize,
    top: f32,
    bottom: f32,
    row_h: f32,
    offset: f32,
    rows: usize,
    k: usize,
}

impl Scroll {
    fn new(m: &M, top: f32, bottom: f32, rows: usize, row_h: f32) -> Self {
        let first = m.n;
        let total = rows as f32 * row_h;
        let room = (bottom - top).max(row_h);
        let offset = if total <= room || m.sel < first {
            0.0
        } else {
            let sel = (m.sel - first).min(rows.saturating_sub(1)) as f32;
            ((sel + 2.0) * row_h - room).clamp(0.0, total - room)
        };
        // whole rows only
        let offset = (offset / row_h).ceil() * row_h;
        Scroll { first, top, bottom, row_h, offset, rows, k: 0 }
    }

    /// The next row's top, or None when it's scrolled out of view (it keeps its place in the selection order).
    fn next(&mut self, m: &mut M) -> Option<f32> {
        let y = self.top + self.k as f32 * self.row_h - self.offset;
        self.k += 1;
        if y < self.top - 0.5 || y + self.row_h - 4.0 > self.bottom + 0.5 {
            m.n += 1;
            return None;
        }
        Some(y)
    }

    /// Where the list's last shown row ends.
    fn end(&self) -> f32 {
        (self.top + self.rows as f32 * self.row_h - self.offset).min(self.bottom)
    }

    /// Marks rows hidden above or below.
    fn arrows(&self, m: &mut M, x: f32) {
        let _ = self.first;
        let shown = ((self.bottom - self.top) / self.row_h).floor() as usize;
        if self.offset > 0.0 {
            m.ui.text(x, self.top - 16.0, 13.0, YELLOW, "▲", Align::Center);
        }
        if (self.offset / self.row_h) as usize + shown < self.rows {
            m.ui.text(x, self.end() - 14.0, 13.0, YELLOW, "▼", Align::Center);
        }
    }
}

/// Which of a setting's steps a value is (the nearest).
fn option(v: u32, opts: &[u32]) -> usize {
    (0..opts.len()).min_by_key(|&i| (opts[i] as i64 - v as i64).abs()).unwrap_or(0)
}

/// The step `d` away from the value's, if there is one.
fn pick(v: u32, opts: &[u32], d: i32) -> Option<u32> {
    if d == 0 {
        return None;
    }
    let i = (option(v, opts) as i32 + d).clamp(0, opts.len() as i32 - 1) as usize;
    (opts[i] != v).then_some(opts[i])
}

fn pct(v: f32) -> String {
    format!("{:.0}%", v * 100.0)
}

fn step(v: &mut f32, d: i32, step: f32, lo: f32, hi: f32) -> bool {
    if d == 0 {
        return false;
    }
    let nv = ((*v + d as f32 * step) / step).round() * step;
    let nv = nv.clamp(lo, hi);
    let changed = (nv - *v).abs() > 1e-5;
    *v = nv;
    changed
}

pub fn draw(ui: &mut Ui, app: &mut App, nav: &MenuNav) {
    // key capture for rebinding comes first
    if let Some((action, slot)) = app.menu.capture {
        capture_screen(ui, app, action, slot);
        return;
    }
    let pointer_moved = nav.pointer != app.menu.last_pointer;
    app.menu.last_pointer = nav.pointer;
    let count = app.menu.count.max(1);
    let mut sel = app.menu.sel.min(count - 1);
    if nav.up {
        sel = (sel + count - 1) % count;
        app.sfx.ui_move();
    }
    if nav.down {
        sel = (sel + 1) % count;
        app.sfx.ui_move();
    }
    let mut m = M { ui, nav, sel, n: 0, hover_moved: pointer_moved, clicked: false, moved: false };
    let (w, h) = (m.ui.w(), m.ui.h());
    let screen = app.screen;
    let tab = app.menu.tab;
    match app.screen {
        Screen::Warning => warning(&mut m, app, w, h),
        Screen::Title => title(&mut m, app, w, h),
        Screen::Pause => pause(&mut m, app, w, h),
        Screen::Settings => settings(&mut m, app, w, h),
        Screen::Results => results(&mut m, app, w, h),
        Screen::Feats => feats(&mut m, app, w, h),
        Screen::Outfit => outfit(&mut m, app, w, h),
        Screen::Dailies => daily(&mut m, app, w, h),
        Screen::Play => {}
    }
    if m.moved {
        app.sfx.ui_move();
    }
    // a button that switched screens (or tabs) has already given the new one a fresh state: keep it
    if app.screen == screen && app.menu.tab == tab && app.menu.capture.is_none() {
        app.menu.count = m.n;
        app.menu.sel = m.sel;
    } else if app.screen == screen && app.menu.tab != tab {
        app.menu.sel = 0;
    }
}

fn center_col(w: f32) -> (f32, f32) {
    let cw = (w - 40.0).min(520.0);
    ((w - cw) * 0.5, cw)
}

fn warning(m: &mut M, app: &mut App, w: f32, h: f32) {
    m.ui.rect(0.0, 0.0, w, h, Rgba(8, 9, 12, 245));
    let (x, cw) = center_col(w);
    let mut y = (h * 0.12).max(20.0);
    m.ui.text(w * 0.5, y, 30.0, YELLOW, "BEFORE YOU PLAY", Align::Center);
    y += 50.0;
    y += m.ui.paragraph(x, y, 16.0, cw, Rgba::WHITE, "Borrowed Time is satire for adults (18+). Every substance in it is made up and so are its effects. Nothing here is advice, and none of it is a good idea in real life.", Align::Left);
    y += 14.0;
    y += m.ui.paragraph(x, y, 16.0, cw, Rgba(255, 190, 190, 255), "Photosensitivity warning: this game has flashing lights, rapid colour changes and screen shake that may trigger seizures in people with photosensitive epilepsy. Reduced flashing tones all of it down.", Align::Left);
    y += 20.0;
    let label = if app.settings.reduced_flashing { "Reduced flashing: ON" } else { "Reduced flashing: OFF" };
    if m.button(x, y, cw, 44.0, label) {
        app.settings.reduced_flashing = !app.settings.reduced_flashing;
        app.settings_changed();
        app.sfx.ui_select();
    }
    y += 54.0;
    if m.button(x, y, cw, 48.0, "I understand, continue") || m.nav.back {
        app.settings.warning_seen = true;
        app.save_settings();
        app.go(Screen::Title);
        app.sfx.ui_select();
    }
}

fn title(m: &mut M, app: &mut App, w: f32, h: f32) {
    m.ui.rect(0.0, 0.0, w, h, Rgba(0, 0, 0, 70));
    let (x, cw) = center_col(w);
    let mut y = (h * 0.1).max(16.0);
    // everything fits the width: the name shrinks, the lines under it wrap
    const NAME: &str = "BORROWED TIME";
    const LINE: &str = "Your clock is always running. Chaos and stashes buy more.";
    let tsize = m.ui.fit_size(if w < 600.0 { 44.0 } else { 64.0 }, w - 28.0, NAME);
    let tw = m.ui.text_width(tsize, NAME);
    let p = &app.profile;
    let info = format!("Best {:.0} s · {} chaos · streak {} · chrome bank Ð{}", p.best_time, p.best_chaos, p.streak, p.chrome);
    let lw = (w - 32.0).min(cw.max(tw));
    let line_h = m.ui.paragraph_height(16.0, lw, LINE);
    let info_h = m.ui.paragraph_height(14.0, lw, &info);
    // a dark plate behind the whole column, so the words read over a bright sky
    let buttons = if app.web { 5.0 } else { 6.0 };
    let block = tsize * 1.15 + line_h + info_h + 30.0 + buttons * 54.0;
    let pw = (cw.max(tw) + 24.0).min(w - 8.0);
    m.ui.rect((w - pw) * 0.5, y - 14.0, pw, block + 20.0, Rgba(8, 9, 12, 165));
    m.ui.text_shadow(w * 0.5, y, tsize, YELLOW, NAME, Align::Center);
    y += tsize * 1.15;
    y += m.ui.paragraph(w * 0.5, y, 16.0, lw, Rgba::WHITE, LINE, Align::Center) + 12.0;
    y += m.ui.paragraph(w * 0.5, y, 14.0, lw, Rgba(210, 214, 220, 255), &info, Align::Center) + 18.0;
    let bh = 46.0;
    let bw = cw.min(360.0);
    let bx = x + (cw - bw) * 0.5;
    if m.button(bx, y, bw, bh, "PLAY") {
        app.sfx.ui_select();
        app.new_run();
        return;
    }
    y += bh + 8.0;
    if m.button(bx, y, bw, bh, "TODAY'S CHALLENGES") {
        app.go(Screen::Dailies);
    }
    y += bh + 8.0;
    if m.button(bx, y, bw, bh, "FEATS") {
        app.go(Screen::Feats);
    }
    y += bh + 8.0;
    if m.button(bx, y, bw, bh, "OUTFIT") {
        app.go(Screen::Outfit);
    }
    y += bh + 8.0;
    if m.button(bx, y, bw, bh, "SETTINGS") {
        app.go(Screen::Settings);
    }
    y += bh + 8.0;
    if !app.web && m.button(bx, y, bw, bh, "QUIT") {
        app.requests.quit = true;
    }
    const NOTE: &str = "Satire for adults (18+). Every substance and effect is made up.";
    let nh = m.ui.paragraph_height(12.0, w - 24.0, NOTE);
    m.ui.paragraph(w * 0.5, h - 12.0 - nh, 12.0, w - 24.0, Rgba(255, 255, 255, 150), NOTE, Align::Center);
}

fn pause(m: &mut M, app: &mut App, w: f32, h: f32) {
    m.ui.rect(0.0, 0.0, w, h, Rgba(0, 0, 0, 140));
    let (x, cw) = center_col(w);
    let bw = cw.min(360.0);
    let bx = x + (cw - bw) * 0.5;
    let mut y = (h * 0.18).max(20.0);
    m.ui.text_shadow(w * 0.5, y, 40.0, YELLOW, "PAUSED", Align::Center);
    y += 64.0;
    if m.button(bx, y, bw, 46.0, "RESUME") || m.nav.back {
        app.screen = Screen::Play;
        app.sfx.ui_select();
        return;
    }
    y += 54.0;
    if m.button(bx, y, bw, 46.0, "RESTART") {
        app.new_run();
        return;
    }
    y += 54.0;
    if m.button(bx, y, bw, 46.0, "SETTINGS") {
        app.go(Screen::Settings);
        return;
    }
    y += 54.0;
    if m.button(bx, y, bw, 46.0, "QUIT TO TITLE") {
        app.go(Screen::Title);
        return;
    }
    y += 70.0;
    let help = "WASD move · mouse look · Shift sprint · Space jump, again to double jump, hold to fly · Click/F tackle or throw · E grab · Q flop · H holler · X first person · R restart";
    m.ui.paragraph(x, y, 13.0, cw, Rgba(210, 214, 220, 255), help, Align::Center);
}

const TABS: [&str; 4] = ["GRAPHICS", "AUDIO", "CONTROLS", "ACCESS"];

fn settings(m: &mut M, app: &mut App, w: f32, h: f32) {
    m.ui.rect(0.0, 0.0, w, h, Rgba(0, 0, 0, 160));
    let (x, cw) = center_col(w);
    let cw = cw.max(300.0).min(w - 20.0);
    let x = x.min((w - cw) * 0.5);
    let mut y = 18.0;
    m.ui.text_shadow(w * 0.5, y, 30.0, YELLOW, "SETTINGS", Align::Center);
    y += 46.0;
    // tabs (left/right on the tab row, or click)
    let tw = cw / 4.0;
    for (k, name) in TABS.iter().enumerate() {
        let tx = x + k as f32 * tw;
        let on = app.menu.tab == k;
        m.ui.rect(tx + 2.0, y, tw - 4.0, 32.0, if on { YELLOW } else { Rgba(255, 255, 255, 24) });
        m.ui.text(tx + tw * 0.5, y + 8.0, 14.0, if on { Rgba(20, 20, 24, 255) } else { Rgba::WHITE }, name, Align::Center);
        if m.hit(tx, y, tw, 32.0, m.nav.click) {
            app.menu.tab = k;
            m.sel = 0;
            app.sfx.ui_select();
        }
    }
    let on_tabs = m.sel == 0;
    let (s, _) = m.item(x, y, cw, 32.0);
    if s {
        m.ui.frame(x, y, cw, 32.0, 2.0, YELLOW);
        if m.nav.left {
            app.menu.tab = (app.menu.tab + 3) % 4;
            app.sfx.ui_move();
        }
        if m.nav.right {
            app.menu.tab = (app.menu.tab + 1) % 4;
            app.sfx.ui_move();
        }
    }
    let _ = on_tabs;
    y += 44.0;
    let hdr = app.hdr;
    let st = &mut app.settings;
    let mut changed = false;
    match app.menu.tab {
        0 => {
            let presets = [Preset::Low, Preset::Medium, Preset::High, Preset::Ultra];
            let names = ["Low", "Medium", "High", "Ultra", "Custom"];
            let on_off = |b: bool| if b { "On" } else { "Off" };
            const NO_HDR: &str = "Not on this device";
            // room below for the frame-time line and the BACK button
            let mut list = Scroll::new(m, y, h - 90.0, 14, 36.0);
            if let Some(y) = list.next(m) {
                let pi = presets.iter().position(|p| *p == st.preset).unwrap_or(4);
                let d = m.row(x, y, cw, "Quality preset", names[pi]);
                if d != 0 {
                    let ni = if pi == 4 { 2 } else { ((pi as i32 + d).rem_euclid(4)) as usize };
                    st.apply_preset(presets[ni]);
                    changed = true;
                }
            }
            if let Some(y) = list.next(m) {
                let d = m.row(x, y, cw, "Look", st.look().name);
                if d != 0 {
                    st.look = (st.look as i32 + d).rem_euclid(Look::PRESETS.len() as i32) as u32;
                    changed = true;
                }
            }
            if let Some(y) = list.next(m) {
                let d = m.row(x, y, cw, "Automatic resolution", on_off(st.auto_resolution));
                if d != 0 {
                    st.auto_resolution = !st.auto_resolution;
                    changed = true;
                }
            }
            if let Some(y) = list.next(m) {
                let d = m.row(x, y, cw, "Render scale", &pct(st.render_scale));
                if step(&mut st.render_scale, d, 0.05, 0.4, 1.0) {
                    st.touch_graphics();
                    changed = true;
                }
            }
            if let Some(y) = list.next(m) {
                let shadow_opts = [0u32, 1024, 2048, 4096];
                let si = shadow_opts.iter().position(|s| *s == st.shadows).unwrap_or(2);
                let d = m.row(x, y, cw, "Shadows", ["Off", "1024", "2048", "4096"][si]);
                if d != 0 {
                    st.shadows = shadow_opts[((si as i32 + d).clamp(0, 3)) as usize];
                    st.touch_graphics();
                    changed = true;
                }
            }
            if let Some(y) = list.next(m) {
                let d = m.row(x, y, cw, "Anti-aliasing", if st.anti_alias { "4×" } else { "Off" });
                if d != 0 {
                    st.anti_alias = !st.anti_alias;
                    st.touch_graphics();
                    changed = true;
                }
            }
            if let Some(y) = list.next(m) {
                let d = m.row(x, y, cw, "Point lights", &st.lights.to_string());
                if d != 0 {
                    st.lights = (st.lights as i32 + d).clamp(0, 8) as u32;
                    st.touch_graphics();
                    changed = true;
                }
            }
            if let Some(y) = list.next(m) {
                let d = m.row(x, y, cw, "Surface textures", ["Off", "Medium", "High"][option(st.textures, &TEXTURES)]);
                if let Some(v) = pick(st.textures, &TEXTURES, d) {
                    st.textures = v;
                    st.touch_graphics();
                    changed = true;
                }
            }
            if let Some(y) = list.next(m) {
                let d = m.row(x, y, cw, "Grass", ["Off", "Near", "Medium", "Far"][option(st.grass, &GRASS)]);
                if let Some(v) = pick(st.grass, &GRASS, d) {
                    st.grass = v;
                    st.touch_graphics();
                    changed = true;
                }
            }
            if let Some(y) = list.next(m) {
                let d = m.row(x, y, cw, "Bloom", if hdr { on_off(st.bloom) } else { NO_HDR });
                if d != 0 && hdr {
                    st.bloom = !st.bloom;
                    st.touch_graphics();
                    changed = true;
                }
            }
            if let Some(y) = list.next(m) {
                let d = m.row(x, y, cw, "Light shafts", if hdr { ["Off", "On", "High"][option(st.light_shafts, &SHAFTS)] } else { NO_HDR });
                if let Some(v) = pick(st.light_shafts, &SHAFTS, if hdr { d } else { 0 }) {
                    st.light_shafts = v;
                    st.touch_graphics();
                    changed = true;
                }
            }
            if let Some(y) = list.next(m) {
                let d = m.row(x, y, cw, "Reflections", if hdr { on_off(st.reflections) } else { NO_HDR });
                if d != 0 && hdr {
                    st.reflections = !st.reflections;
                    st.touch_graphics();
                    changed = true;
                }
            }
            if let Some(y) = list.next(m) {
                let d = m.row(x, y, cw, "Field of view", &format!("{:.0}°", st.fov));
                changed |= step(&mut st.fov, d, 5.0, 55.0, 100.0);
            }
            if let Some(y) = list.next(m) {
                let d = m.row(x, y, cw, "Fullscreen", on_off(st.fullscreen));
                if d != 0 {
                    st.fullscreen = !st.fullscreen;
                    app.requests.fullscreen = Some(st.fullscreen);
                    changed = true;
                }
            }
            list.arrows(m, x + cw - 12.0);
            y = list.end();
            let avg = app.governor.average_ms();
            m.ui.text(
                x,
                y + 4.0,
                13.0,
                Rgba(200, 204, 210, 255),
                &format!("{:.1} ms a frame · render scale now {:.0}%", avg, app.quality().render_scale * 100.0),
                Align::Left,
            );
            y += 26.0;
        }
        1 => {
            let rows: [(&str, &mut f32); 4] = [
                ("Master", &mut st.volumes.master),
                ("Music", &mut st.volumes.music),
                ("Effects", &mut st.volumes.sfx),
                ("Ambience", &mut st.volumes.ambience),
            ];
            for (label, v) in rows {
                let d = m.row(x, y, cw, label, &pct(*v));
                changed |= step(v, d, 0.05, 0.0, 1.0);
                y += 38.0;
            }
        }
        2 => {
            let d = m.row(x, y, cw, "Look speed", &format!("{:.1}×", st.look_speed));
            changed |= step(&mut st.look_speed, d, 0.1, 0.2, 3.0);
            y += 38.0;
            let d = m.row(x, y, cw, "Invert look up/down", if st.invert_y { "On" } else { "Off" });
            if d != 0 {
                st.invert_y = !st.invert_y;
                changed = true;
            }
            y += 38.0;
            let d = m.row(x, y, cw, "Controller rumble", if st.rumble { "On" } else { "Off" });
            if d != 0 {
                st.rumble = !st.rumble;
                changed = true;
            }
            y += 42.0;
            m.ui.text(x, y, 13.0, Rgba(200, 204, 210, 255), "Keys: select a slot and press the new key (Esc cancels). A key in use swaps over.", Align::Left);
            y += 22.0;
            // two columns of slots per action, scrolled to keep the selection in view
            let row_h = 32.0;
            let visible = ((h - y - 70.0) / row_h).floor().max(3.0) as usize;
            let first_slot = m.n;
            let sel_row = m.sel.saturating_sub(first_slot) / 2;
            let start = sel_row.saturating_sub(visible.saturating_sub(1)).min(Action::ALL.len().saturating_sub(visible));
            for (k, a) in Action::ALL.iter().enumerate() {
                let keys = st.bindings.keys(*a);
                let in_view = k >= start && k < start + visible;
                let ry = y + (k as f32 - start as f32) * row_h;
                let sw = (cw - 160.0) * 0.5;
                for (slot, key) in keys.iter().enumerate() {
                    let sx = x + 160.0 + slot as f32 * (sw + 4.0);
                    if in_view {
                        let (s, act) = m.item(sx, ry, sw, row_h - 4.0);
                        m.ui.rect(sx, ry, sw, row_h - 4.0, if s { YELLOW } else { Rgba(255, 255, 255, 22) });
                        let name = if key.is_empty() { "—".to_string() } else { key_name(key) };
                        m.ui.text(sx + sw * 0.5, ry + 6.0, 14.0, if s { Rgba(20, 20, 24, 255) } else { Rgba::WHITE }, &name, Align::Center);
                        if act {
                            app.menu.capture = Some((*a, slot));
                        }
                    } else {
                        m.n += 1;
                    }
                }
                if in_view {
                    m.ui.text(x, ry + 6.0, 14.0, Rgba::WHITE, a.label(), Align::Left);
                }
            }
            y += visible as f32 * row_h + 6.0;
            if m.button(x, y, cw, 34.0, "Reset keys to defaults") {
                st.bindings = Default::default();
                changed = true;
            }
            y += 40.0;
        }
        _ => {
            let d = m.row(x, y, cw, "Reduced flashing", if st.reduced_flashing { "On" } else { "Off" });
            if d != 0 {
                st.reduced_flashing = !st.reduced_flashing;
                changed = true;
            }
            y += 38.0;
            let d = m.row(x, y, cw, "Camera shake", &pct(st.shake));
            changed |= step(&mut st.shake, d, 0.1, 0.0, 1.0);
            y += 38.0;
            let d = m.row(x, y, cw, "Interface size", &pct(st.ui_scale));
            changed |= step(&mut st.ui_scale, d, 0.05, 0.75, 1.5);
            y += 38.0;
            let d = m.row(x, y, cw, "Hourly break reminder", if st.break_reminder { "On" } else { "Off" });
            if d != 0 {
                st.break_reminder = !st.break_reminder;
                changed = true;
            }
            y += 38.0;
            let d = m.row(x, y, cw, "Aim assist", if st.aim_assist { "On" } else { "Off" });
            if d != 0 {
                st.aim_assist = !st.aim_assist;
                changed = true;
            }
            y += 38.0;
        }
    }
    if changed {
        app.settings_changed();
        app.sfx.ui_move();
    }
    y += 8.0;
    if m.button(x, y.min(h - 54.0), cw, 44.0, "BACK") || m.nav.back {
        app.save_settings();
        let back = app.back_to;
        app.screen = back;
        app.menu = app.menu.fresh();
        app.sfx.ui_back();
    }
}

fn capture_screen(ui: &mut Ui, app: &mut App, action: Action, slot: usize) {
    let (w, h) = (ui.w(), ui.h());
    ui.rect(0.0, 0.0, w, h, Rgba(0, 0, 0, 200));
    ui.text_shadow(w * 0.5, h * 0.4, 24.0, YELLOW, &format!("Press a key for {} (slot {})", action.label(), slot + 1), Align::Center);
    ui.text(w * 0.5, h * 0.4 + 40.0, 14.0, Rgba::WHITE, "Esc cancels", Align::Center);
    let _ = app;
}

/// Called by the platform layer with the first key pressed while a rebind waits.
pub fn capture_key(app: &mut App, key: &str) {
    let Some((action, slot)) = app.menu.capture.take() else { return };
    if key == "Escape" {
        app.sfx.ui_back();
        return;
    }
    if let Some(other) = app.settings.bindings.rebind(action, slot, key) {
        app.run.toast("Key swapped", &format!("{} moved to {}", key_name(key), other.label()), 0x9ad0ff);
    }
    app.settings_changed();
    app.sfx.ui_select();
}

fn results(m: &mut M, app: &mut App, w: f32, h: f32) {
    m.ui.rect(0.0, 0.0, w, h, Rgba(10, 10, 14, 200));
    let (x, cw) = center_col(w);
    let mut y = (h * 0.06).max(12.0);
    m.ui.text_shadow(w * 0.5, y, 36.0, Rgba(200, 200, 210, 255), "THE COMEDOWN WINS", Align::Center);
    y += 54.0;
    let r = &app.run;
    let lines = [
        ("Lasted", format!("{:.1} s", r.elapsed)),
        ("Chaos", format!("{}", r.points)),
        ("Dollas", format!("Ð{}", r.dollas())),
        ("Into the chrome bank (10%)", format!("Ð{}", app.deposit)),
        ("People knocked down", format!("{}", r.stats.knockdowns)),
        ("Cops knocked down", format!("{}", r.stats.cops_down)),
        ("Windows", format!("{}", r.stats.windows)),
        ("Stashes", format!("{}", r.stats.stashes)),
        ("Highest heat", format!("{} stars", r.stats.max_stars)),
        ("Busts", format!("{}", r.stats.busts)),
    ];
    m.panel(x, y, cw, lines.len() as f32 * 24.0 + 16.0);
    y += 10.0;
    for (k, v) in lines {
        m.ui.text(x + 14.0, y, 15.0, Rgba(210, 214, 220, 255), k, Align::Left);
        m.ui.text(x + cw - 14.0, y, 15.0, Rgba::WHITE, &v, Align::Right);
        y += 24.0;
    }
    y += 14.0;
    if !app.new_feats.is_empty() {
        m.ui.text(x, y, 16.0, YELLOW, &format!("New feats: {}", app.new_feats.join(", ")), Align::Left);
        y += 26.0;
    }
    let today = bt_engine::clock::today();
    if app.profile.daily.day == today {
        for (k, &ci) in dailies(today).iter().enumerate() {
            let c = &DAILY_POOL[ci];
            let p = app.profile.daily.progress[k].min(c.target);
            let done = app.profile.daily.done[k];
            m.ui.text(
                x,
                y,
                14.0,
                if done { Rgba(125, 255, 176, 255) } else { Rgba::WHITE },
                &format!("{} {} ({}/{})", if done { "✓" } else { "•" }, c.text, p, c.target),
                Align::Left,
            );
            y += 22.0;
        }
        m.ui.text(x, y, 14.0, Rgba(210, 214, 220, 255), &format!("Daily streak: {}", app.profile.streak), Align::Left);
        y += 30.0;
    }
    let bw = (cw - 10.0) * 0.5;
    let by = y.min(h - 56.0);
    if m.button(x, by, bw, 46.0, "AGAIN") {
        app.new_run();
        return;
    }
    if m.button(x + bw + 10.0, by, bw, 46.0, "TITLE") || m.nav.back {
        app.go(Screen::Title);
    }
}

/// `text` cut down with an ellipsis to fit `max_w` at `size`.
fn fit(ui: &mut Ui, size: f32, max_w: f32, text: &str) -> String {
    if ui.text_width(size, text) <= max_w {
        return text.to_string();
    }
    let mut t: Vec<char> = text.chars().collect();
    while !t.is_empty() {
        t.pop();
        let s: String = t.iter().collect::<String>() + "…";
        if ui.text_width(size, &s) <= max_w {
            return s;
        }
    }
    String::new()
}

fn feats(m: &mut M, app: &mut App, w: f32, h: f32) {
    m.ui.rect(0.0, 0.0, w, h, Rgba(0, 0, 0, 190));
    let cw = (w - 32.0).min(1040.0);
    let x = (w - cw) * 0.5;
    let mut y = 18.0;
    let got = FEATS.iter().filter(|f| app.profile.feats.contains(f.name)).count();
    m.ui.text_shadow(w * 0.5, y, 30.0, YELLOW, &format!("FEATS  {got}/{}", FEATS.len()), Align::Center);
    y += 44.0;
    m.ui.text(w * 0.5, y, 13.0, Rgba(200, 204, 210, 255), "What a feat asks for stays hidden until you earn it.", Align::Center);
    y += 28.0;
    // two columns when there's room; otherwise one that scrolls (drag, wheel, arrows)
    let cols = if cw >= 760.0 { 2 } else { 1 };
    let gap = 18.0;
    let colw = (cw - gap * (cols as f32 - 1.0)) / cols as f32;
    let row_h = 46.0;
    let rows = FEATS.len().div_ceil(cols);
    let (top, bottom) = (y, h - 66.0);
    let view = (bottom - top).max(row_h);
    let max_scroll = (rows as f32 * row_h - view).max(0.0);
    let s = &mut app.menu.scroll;
    *s -= m.nav.drag_y + m.nav.scroll * row_h;
    if m.nav.up {
        *s -= row_h;
    }
    if m.nav.down {
        *s += row_h;
    }
    *s = s.clamp(0.0, max_scroll);
    let scroll = *s;
    for (k, f) in FEATS.iter().enumerate() {
        let fx = x + (k % cols) as f32 * (colw + gap);
        let fy = top + (k / cols) as f32 * row_h - scroll;
        if fy < top - 0.5 || fy + row_h > bottom + 0.5 {
            continue;
        }
        let earned = app.profile.feats.contains(f.name);
        m.ui.rect(fx, fy, colw, row_h - 6.0, Rgba(255, 255, 255, if earned { 20 } else { 9 }));
        star(m.ui, fx + 16.0, fy + 20.0, 8.0, earned, if earned { YELLOW } else { Rgba(120, 124, 130, 255) });
        let tw = colw - 40.0;
        if earned {
            let name = fit(m.ui, 15.0, tw, &format!("{}  +{:.0} s", f.name, f.bonus));
            m.ui.text(fx + 32.0, fy + 3.0, 15.0, Rgba::WHITE, &name, Align::Left);
            let how = fit(m.ui, 12.5, tw, f.how);
            m.ui.text(fx + 32.0, fy + 21.0, 12.5, Rgba(190, 194, 200, 255), &how, Align::Left);
        } else {
            m.ui.text(fx + 32.0, fy + 11.0, 15.0, Rgba(140, 144, 150, 255), "???", Align::Left);
        }
    }
    if max_scroll > 0.0 {
        // a thin bar on the right shows where in the list you are
        let bx = x + cw + 6.0;
        m.ui.rect(bx, top, 3.0, view, Rgba(255, 255, 255, 30));
        let th = (view * view / (rows as f32 * row_h)).max(24.0);
        m.ui.rect(bx, top + (view - th) * scroll / max_scroll, 3.0, th, YELLOW);
    }
    if m.button(x, h - 56.0, cw, 44.0, "BACK") || m.nav.back {
        app.go(Screen::Title);
    }
}

fn outfit(m: &mut M, app: &mut App, w: f32, h: f32) {
    // wide: the menu on the left half, the character on the right; tall: the character on top, the menu below
    let wide = w >= 700.0 && w >= h;
    let top = if wide { 0.0 } else { (h * 0.46).min(h - 330.0).max(0.0) };
    if wide {
        m.ui.rect(0.0, 0.0, w * 0.5, h, Rgba(0, 0, 0, 170));
    } else {
        m.ui.rect(0.0, top, w, h - top, Rgba(0, 0, 0, 185));
    }
    let cw = if wide { (w * 0.5 - 40.0).min(460.0) } else { w - 40.0 };
    let x = 20.0;
    let mut y = top + 18.0;
    m.ui.text_shadow(x, y, 30.0, YELLOW, "OUTFIT", Align::Left);
    y += 50.0;
    let o = &mut app.profile.outfit;
    let mut changed = false;
    let d = m.row(x, y, cw, "Shirt", &format!("{}/{}", o.shirt + 1, OUTFIT_SHIRTS.len()));
    if d != 0 {
        o.shirt = (o.shirt as i32 + d).rem_euclid(OUTFIT_SHIRTS.len() as i32) as usize;
        changed = true;
    }
    y += 38.0;
    let d = m.row(x, y, cw, "Trousers", &format!("{}/{}", o.pants + 1, OUTFIT_PANTS.len()));
    if d != 0 {
        o.pants = (o.pants as i32 + d).rem_euclid(OUTFIT_PANTS.len() as i32) as usize;
        changed = true;
    }
    y += 38.0;
    let d = m.row(x, y, cw, "Skin", &format!("{}/{}", o.skin + 1, OUTFIT_SKINS.len()));
    if d != 0 {
        o.skin = (o.skin as i32 + d).rem_euclid(OUTFIT_SKINS.len() as i32) as usize;
        changed = true;
    }
    y += 38.0;
    // items: locked ones say a feat unlocks them, without naming it
    let unlocked: Vec<usize> = (0..ITEMS.len()).filter(|&i| ITEMS[i].2.is_empty() || app.profile.feats.contains(ITEMS[i].2)).collect();
    let cur = ITEMS.iter().position(|it| it.0 == o.item).unwrap_or(0);
    let d = m.row(x, y, cw, "Item", ITEMS[cur].1);
    if d != 0 {
        let k = unlocked.iter().position(|&i| i == cur).unwrap_or(0) as i32;
        let next = unlocked[((k + d).rem_euclid(unlocked.len() as i32)) as usize];
        o.item = ITEMS[next].0.to_string();
        changed = true;
    }
    y += 44.0;
    let locked = ITEMS.len() - unlocked.len();
    if locked > 0 {
        m.ui.text(x, y, 13.0, Rgba(200, 204, 210, 255), &format!("{locked} more items unlock with feats."), Align::Left);
        y += 24.0;
    }
    if changed {
        let look = crate::player::outfit_look(&app.profile.outfit);
        app.player.look = look;
        app.player.item = app.profile.outfit.item.clone();
        app.save_profile();
        app.sfx.ui_move();
    }
    if m.button(x, (y + 10.0).min(h - 56.0), cw, 44.0, "BACK") || m.nav.back {
        app.go(Screen::Title);
    }
}

fn daily(m: &mut M, app: &mut App, w: f32, h: f32) {
    m.ui.rect(0.0, 0.0, w, h, Rgba(0, 0, 0, 170));
    let (x, cw) = center_col(w);
    let mut y = 18.0;
    m.ui.text_shadow(w * 0.5, y, 30.0, YELLOW, "TODAY'S CHALLENGES", Align::Center);
    y += 50.0;
    let today = bt_engine::clock::today();
    let p = &app.profile;
    let fresh = p.daily.day != today;
    for (k, &ci) in dailies(today).iter().enumerate() {
        let c = &DAILY_POOL[ci];
        let prog = if fresh { 0 } else { p.daily.progress[k] };
        let done = !fresh && p.daily.done[k];
        m.panel(x, y, cw, 64.0);
        m.ui.text(x + 14.0, y + 12.0, 17.0, if done { Rgba(125, 255, 176, 255) } else { Rgba::WHITE }, c.text, Align::Left);
        let frac = (prog as f32 / c.target as f32).clamp(0.0, 1.0);
        m.ui.rect(x + 14.0, y + 42.0, cw - 28.0, 8.0, Rgba(255, 255, 255, 30));
        m.ui.rect(x + 14.0, y + 42.0, (cw - 28.0) * frac, 8.0, if done { Rgba(125, 255, 176, 255) } else { YELLOW });
        m.ui.text(x + cw - 14.0, y + 12.0, 14.0, Rgba(210, 214, 220, 255), &format!("{}/{}", prog.min(c.target), c.target), Align::Right);
        y += 74.0;
    }
    let streak = format!("Daily streak: {} (finish all three on consecutive days)", p.streak);
    m.ui.paragraph(w * 0.5, y + 6.0, 16.0, cw, Rgba::WHITE, &streak, Align::Center);
    let _ = INK;
    if m.button(x, h - 56.0, cw, 44.0, "BACK") || m.nav.back {
        app.go(Screen::Title);
    }
}
