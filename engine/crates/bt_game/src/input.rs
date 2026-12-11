//! Input: raw events from the keyboard, mouse, gamepad and touch screen become game controls through rebindable
//! bindings, and menu navigation (up, down, left, right, select, back) for every device.

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Action {
    Forward,
    Back,
    Left,
    Right,
    Jump,
    Sprint,
    Tackle,
    Grab,
    Flop,
    Holler,
    Camera,
    Pause,
    Restart,
}

impl Action {
    /// In the order the Controls menu lists them.
    pub const ALL: [Action; 13] = [
        Action::Forward,
        Action::Back,
        Action::Left,
        Action::Right,
        Action::Jump,
        Action::Sprint,
        Action::Tackle,
        Action::Grab,
        Action::Flop,
        Action::Holler,
        Action::Camera,
        Action::Pause,
        Action::Restart,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Action::Forward => "Move forward",
            Action::Back => "Move back",
            Action::Left => "Move left",
            Action::Right => "Move right",
            Action::Jump => "Jump (hold to fly)",
            Action::Sprint => "Sprint",
            Action::Tackle => "Tackle / throw",
            Action::Grab => "Grab / use",
            Action::Flop => "Flop",
            Action::Holler => "Holler",
            Action::Camera => "First person",
            Action::Pause => "Pause",
            Action::Restart => "Restart run",
        }
    }

    /// Primary and secondary keys.
    pub fn defaults(self) -> [&'static str; 2] {
        match self {
            Action::Forward => ["KeyW", "ArrowUp"],
            Action::Back => ["KeyS", "ArrowDown"],
            Action::Left => ["KeyA", "ArrowLeft"],
            Action::Right => ["KeyD", "ArrowRight"],
            Action::Jump => ["Space", ""],
            Action::Sprint => ["ShiftLeft", ""],
            Action::Tackle => ["Mouse0", "KeyF"],
            Action::Grab => ["KeyE", ""],
            Action::Flop => ["KeyQ", ""],
            Action::Holler => ["KeyH", ""],
            Action::Camera => ["KeyX", ""],
            Action::Pause => ["Escape", "KeyP"],
            Action::Restart => ["KeyR", ""],
        }
    }
}

/// Action → [primary, secondary] key names (winit key codes such as "KeyW", or "Mouse0" for the left button).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bindings(pub BTreeMap<Action, [String; 2]>);

impl Default for Bindings {
    fn default() -> Self {
        Self(Action::ALL.iter().map(|a| (*a, a.defaults().map(String::from))).collect())
    }
}

impl Bindings {
    pub fn keys(&self, a: Action) -> [String; 2] {
        self.0.get(&a).cloned().unwrap_or_else(|| a.defaults().map(String::from))
    }

    /// Binds `key` to `a` in `slot` (0 primary, 1 secondary). If another action used that key, it gets this slot's
    /// old key instead (a swap), so no key ever does two things.
    pub fn rebind(&mut self, a: Action, slot: usize, key: &str) -> Option<Action> {
        let old = self.keys(a)[slot].clone();
        let mut swapped = None;
        for (other, keys) in self.0.iter_mut() {
            if *other == a {
                continue;
            }
            for k in keys.iter_mut() {
                if k == key {
                    *k = old.clone();
                    swapped = Some(*other);
                }
            }
        }
        let mut keys = self.keys(a);
        if keys[1 - slot] == key {
            keys[1 - slot] = old;
        }
        keys[slot] = key.to_string();
        self.0.insert(a, keys);
        swapped
    }

    pub fn action_for(&self, key: &str) -> Option<Action> {
        Action::ALL.iter().copied().find(|a| self.keys(*a).iter().any(|k| k == key))
    }
}

/// A readable name for a key code.
pub fn key_name(code: &str) -> String {
    if code.is_empty() {
        return "—".into();
    }
    if let Some(c) = code.strip_prefix("Key") {
        return c.to_string();
    }
    if let Some(d) = code.strip_prefix("Digit") {
        return d.to_string();
    }
    match code {
        "Mouse0" => "Left click".into(),
        "Mouse1" => "Right click".into(),
        "Mouse2" => "Middle click".into(),
        "ShiftLeft" => "Left Shift".into(),
        "ShiftRight" => "Right Shift".into(),
        "ControlLeft" => "Left Ctrl".into(),
        "ControlRight" => "Right Ctrl".into(),
        "AltLeft" => "Left Alt".into(),
        "AltRight" => "Right Alt".into(),
        "ArrowUp" => "↑".into(),
        "ArrowDown" => "↓".into(),
        "ArrowLeft" => "←".into(),
        "ArrowRight" => "→".into(),
        "Escape" => "Esc".into(),
        other => other.to_string(),
    }
}

/// Gamepad buttons in the browser's "standard" mapping order (also used for native pads).
pub mod pad {
    pub const A: u32 = 1 << 0;
    pub const B: u32 = 1 << 1;
    pub const X: u32 = 1 << 2;
    pub const Y: u32 = 1 << 3;
    pub const LB: u32 = 1 << 4;
    pub const RB: u32 = 1 << 5;
    pub const LT: u32 = 1 << 6;
    pub const RT: u32 = 1 << 7;
    pub const BACK: u32 = 1 << 8;
    pub const START: u32 = 1 << 9;
    pub const L3: u32 = 1 << 10;
    pub const R3: u32 = 1 << 11;
    pub const UP: u32 = 1 << 12;
    pub const DOWN: u32 = 1 << 13;
    pub const LEFT: u32 = 1 << 14;
    pub const RIGHT: u32 = 1 << 15;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Pad {
    pub connected: bool,
    pub lx: f32,
    pub ly: f32,
    pub rx: f32,
    pub ry: f32,
    pub lt: f32,
    pub rt: f32,
    pub held: u32,
    pub pressed: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TouchPhase {
    Start,
    Move,
    End,
}

#[derive(Clone, Copy, Debug)]
pub struct Touch {
    pub id: u64,
    /// Logical pixels.
    pub pos: (f32, f32),
    pub phase: TouchPhase,
}

/// Everything the platform layer collected since the last frame.
#[derive(Clone, Debug, Default)]
pub struct RawInput {
    pub held: HashSet<String>,
    pub pressed: Vec<String>,
    pub mouse_delta: (f32, f32),
    /// Cursor movement (logical pixels) while the right button is held without the pointer locked: drag to look.
    pub drag_delta: (f32, f32),
    /// Cursor position in logical pixels.
    pub cursor: Option<(f32, f32)>,
    pub scroll: f32,
    pub pad: Pad,
    pub touches: Vec<Touch>,
    /// True when the platform has the pointer locked for mouse look.
    pub pointer_locked: bool,
}

impl RawInput {
    /// Clears the per-frame parts (presses, deltas, touches) and keeps what's held.
    pub fn end_frame(&mut self) {
        self.pressed.clear();
        self.mouse_delta = (0.0, 0.0);
        self.drag_delta = (0.0, 0.0);
        self.scroll = 0.0;
        self.pad.pressed = 0;
        self.touches.clear();
    }

    pub fn press(&mut self, key: &str) {
        if self.held.insert(key.to_string()) {
            self.pressed.push(key.to_string());
        }
    }

    pub fn release(&mut self, key: &str) {
        self.held.remove(key);
    }
}

/// What the player wants this frame, from every device combined.
#[derive(Clone, Copy, Debug, Default)]
pub struct Controls {
    /// x: right, y: forward, length up to 1.
    pub mv: (f32, f32),
    /// Radians to turn (yaw right, pitch up).
    pub look: (f32, f32),
    pub jump: bool,
    pub jump_pressed: bool,
    pub sprint: bool,
    pub tackle: bool,
    pub grab: bool,
    pub flop: bool,
    pub holler: bool,
    pub camera: bool,
    pub pause: bool,
    pub restart: bool,
    pub zoom: f32,
    /// Any button or key at all (for "press anything" screens).
    pub any: bool,
}

/// Menu navigation from every device.
#[derive(Clone, Copy, Debug, Default)]
pub struct MenuNav {
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    pub select: bool,
    pub back: bool,
    /// A click or tap this frame, logical pixels.
    pub click: Option<(f32, f32)>,
    /// Where the pointer is (mouse) or is pressing (touch), logical pixels.
    pub pointer: Option<(f32, f32)>,
    /// Held pointer (dragging a slider).
    pub dragging: bool,
    pub scroll: f32,
    /// How far a finger dragged up or down this frame (logical pixels), for scrolling lists.
    pub drag_y: f32,
}

/// The finger on the move stick: its id, where it came down, and where it is now.
type StickTouch = (u64, (f32, f32), (f32, f32));

/// The on-screen controls for touch screens.
#[derive(Clone, Debug, Default)]
pub struct TouchPad {
    pub enabled: bool,
    stick: Option<StickTouch>,
    look: Option<(u64, (f32, f32))>,
    buttons: Vec<(u64, TouchButton)>,
    pressed: Vec<TouchButton>,
    look_delta: (f32, f32),
    tap: Option<(f32, f32)>,
    pub last_pos: Option<(f32, f32)>,
    /// A finger down on a menu, and how far it dragged vertically this frame.
    menu_touch: Option<(u64, (f32, f32))>,
    pub menu_drag: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchButton {
    Jump,
    Tackle,
    Grab,
    Flop,
    Holler,
    Camera,
    Pause,
}

impl TouchButton {
    pub const ALL: [TouchButton; 7] =
        [TouchButton::Jump, TouchButton::Tackle, TouchButton::Grab, TouchButton::Flop, TouchButton::Holler, TouchButton::Camera, TouchButton::Pause];
    pub fn label(self) -> &'static str {
        match self {
            TouchButton::Jump => "JUMP",
            TouchButton::Tackle => "TACKLE",
            TouchButton::Grab => "GRAB",
            TouchButton::Flop => "FLOP",
            TouchButton::Holler => "YELL",
            TouchButton::Camera => "1P",
            TouchButton::Pause => "II",
        }
    }
    /// Centre and radius on a screen `w` x `h` logical pixels.
    pub fn place(self, w: f32, h: f32) -> (f32, f32, f32) {
        let r = (w.min(h) * 0.075).clamp(26.0, 44.0);
        match self {
            TouchButton::Jump => (w - r * 1.4, h - r * 1.5, r * 1.15),
            TouchButton::Tackle => (w - r * 3.9, h - r * 1.3, r),
            TouchButton::Grab => (w - r * 1.5, h - r * 4.1, r),
            TouchButton::Flop => (w - r * 3.8, h - r * 3.6, r * 0.85),
            TouchButton::Holler => (w - r * 6.0, h - r * 1.2, r * 0.8),
            TouchButton::Camera => (w - r * 1.2, r * 3.4, r * 0.7),
            TouchButton::Pause => (w * 0.5 + 92.0, 30.0, 18.0),
        }
    }
}

impl TouchPad {
    /// Stick centre (where the thumb went down) and current position, for drawing.
    pub fn stick(&self) -> Option<((f32, f32), (f32, f32))> {
        self.stick.map(|(_, o, c)| (o, c))
    }

    pub fn held(&self, b: TouchButton) -> bool {
        self.buttons.iter().any(|(_, x)| *x == b)
    }

    /// Feeds this frame's touches. In play, the left half is a floating stick, the right half looks, and buttons
    /// sit on the right. In menus, touches only tap.
    pub fn feed(&mut self, touches: &[Touch], w: f32, h: f32, in_play: bool) {
        self.pressed.clear();
        self.look_delta = (0.0, 0.0);
        self.tap = None;
        self.menu_drag = 0.0;
        for t in touches {
            self.enabled = true;
            self.last_pos = Some(t.pos);
            match t.phase {
                TouchPhase::Start => {
                    if !in_play {
                        self.tap = Some(t.pos);
                        self.menu_touch = Some((t.id, t.pos));
                        continue;
                    }
                    if let Some(b) = TouchButton::ALL.iter().copied().find(|b| {
                        let (x, y, r) = b.place(w, h);
                        (t.pos.0 - x).powi(2) + (t.pos.1 - y).powi(2) <= (r * 1.25).powi(2)
                    }) {
                        self.buttons.push((t.id, b));
                        self.pressed.push(b);
                    } else if t.pos.0 < w * 0.45 && self.stick.is_none() {
                        self.stick = Some((t.id, t.pos, t.pos));
                    } else if self.look.is_none() {
                        self.look = Some((t.id, t.pos));
                    }
                }
                TouchPhase::Move => {
                    if let Some((id, last)) = self.menu_touch
                        && id == t.id
                    {
                        self.menu_drag += t.pos.1 - last.1;
                        self.menu_touch = Some((id, t.pos));
                    }
                    if let Some((id, o, _)) = self.stick
                        && id == t.id
                    {
                        self.stick = Some((id, o, t.pos));
                    }
                    if let Some((id, last)) = self.look
                        && id == t.id
                    {
                        self.look_delta.0 += t.pos.0 - last.0;
                        self.look_delta.1 += t.pos.1 - last.1;
                        self.look = Some((id, t.pos));
                    }
                }
                TouchPhase::End => {
                    if self.menu_touch.is_some_and(|s| s.0 == t.id) {
                        self.menu_touch = None;
                    }
                    if self.stick.is_some_and(|s| s.0 == t.id) {
                        self.stick = None;
                    }
                    if self.look.is_some_and(|s| s.0 == t.id) {
                        self.look = None;
                    }
                    self.buttons.retain(|(id, _)| *id != t.id);
                }
            }
        }
        if !in_play {
            self.stick = None;
            self.look = None;
            self.buttons.clear();
        }
    }
}

/// Turns raw input into controls with the player's bindings and look settings.
pub fn controls(raw: &RawInput, binds: &Bindings, touch: &TouchPad, look_speed: f32, invert_y: bool, dt: f32) -> Controls {
    let held = |a: Action| binds.keys(a).iter().any(|k| !k.is_empty() && raw.held.contains(k));
    let pressed = |a: Action| binds.keys(a).iter().any(|k| !k.is_empty() && raw.pressed.iter().any(|p| p == k));
    let p = &raw.pad;
    let dead = |v: f32| if v.abs() < 0.18 { 0.0 } else { (v - 0.18 * v.signum()) / 0.82 };
    let mut mx = (held(Action::Right) as i32 - held(Action::Left) as i32) as f32 + dead(p.lx);
    let mut my = (held(Action::Forward) as i32 - held(Action::Back) as i32) as f32 - dead(p.ly);
    if let Some((o, c)) = touch.stick() {
        let r = 56.0;
        mx += ((c.0 - o.0) / r).clamp(-1.0, 1.0);
        my -= ((c.1 - o.1) / r).clamp(-1.0, 1.0);
    }
    let len = (mx * mx + my * my).sqrt();
    if len > 1.0 {
        mx /= len;
        my /= len;
    }
    let inv = if invert_y { -1.0 } else { 1.0 };
    // mouse: 0.0022 rad per pixel at look speed 1 (about 41 cm per 360° at 800 dpi); pad: 3 rad/s at full tilt
    let mut yaw = 0.0;
    let mut pitch = 0.0;
    if raw.pointer_locked {
        yaw += raw.mouse_delta.0 * 0.0022 * look_speed;
        pitch -= raw.mouse_delta.1 * 0.0022 * look_speed * inv;
    } else {
        // dragging with the right button where the pointer can't be locked: about 1,260 px for a full turn
        yaw += raw.drag_delta.0 * 0.005 * look_speed;
        pitch -= raw.drag_delta.1 * 0.005 * look_speed * inv;
    }
    let curve = |v: f32| v * v.abs();
    yaw += curve(dead(p.rx)) * 3.0 * look_speed * dt;
    pitch -= curve(dead(p.ry)) * 2.2 * look_speed * dt * inv;
    yaw += touch.look_delta.0 * 0.006 * look_speed;
    pitch -= touch.look_delta.1 * 0.006 * look_speed * inv;
    let tb = |b: TouchButton| touch.pressed.contains(&b);
    let pad_pressed = |m: u32| p.pressed & m != 0;
    let pad_held = |m: u32| p.held & m != 0;
    Controls {
        mv: (mx, my),
        look: (yaw, pitch),
        jump: held(Action::Jump) || pad_held(pad::A) || touch.held(TouchButton::Jump),
        jump_pressed: pressed(Action::Jump) || pad_pressed(pad::A) || tb(TouchButton::Jump),
        sprint: held(Action::Sprint) || pad_held(pad::L3) || p.lt > 0.5,
        tackle: pressed(Action::Tackle) || pad_pressed(pad::X) || pad_pressed(pad::RT) || tb(TouchButton::Tackle),
        grab: pressed(Action::Grab) || pad_pressed(pad::Y) || tb(TouchButton::Grab),
        flop: pressed(Action::Flop) || pad_pressed(pad::B) || tb(TouchButton::Flop),
        holler: pressed(Action::Holler) || pad_pressed(pad::LB) || tb(TouchButton::Holler),
        camera: pressed(Action::Camera) || pad_pressed(pad::R3) || tb(TouchButton::Camera),
        pause: pressed(Action::Pause) || pad_pressed(pad::START) || tb(TouchButton::Pause),
        restart: pressed(Action::Restart),
        zoom: -raw.scroll + if pad_pressed(pad::UP) { -1.0 } else { 0.0 } + if pad_pressed(pad::DOWN) { 1.0 } else { 0.0 },
        any: !raw.pressed.is_empty() || p.pressed != 0 || !touch.pressed.is_empty(),
    }
}

/// Menu navigation from keys, the pad, the mouse and taps.
pub fn menu_nav(raw: &RawInput, touch: &TouchPad) -> MenuNav {
    let k = |name: &str| raw.pressed.iter().any(|p| p == name);
    let p = raw.pad.pressed;
    let mouse_click = raw.pressed.iter().any(|p| p == "Mouse0");
    MenuNav {
        up: k("ArrowUp") || k("KeyW") || p & pad::UP != 0,
        down: k("ArrowDown") || k("KeyS") || p & pad::DOWN != 0,
        left: k("ArrowLeft") || k("KeyA") || p & pad::LEFT != 0,
        right: k("ArrowRight") || k("KeyD") || p & pad::RIGHT != 0,
        select: k("Enter") || k("Space") || k("NumpadEnter") || p & pad::A != 0,
        back: k("Escape") || k("Backspace") || p & (pad::B | pad::START) != 0,
        click: if mouse_click { raw.cursor } else { touch.tap },
        pointer: raw.cursor.or(touch.last_pos),
        dragging: raw.held.contains("Mouse0"),
        scroll: raw.scroll,
        drag_y: touch.menu_drag,
    }
}

/// Edge-detects analog sticks into menu presses (a stick pushed past 0.6 counts once, with key-repeat after 0.4 s).
#[derive(Default)]
pub struct StickRepeat {
    held: Option<(u32, f32)>,
}

impl StickRepeat {
    pub fn update(&mut self, pad: &Pad, dt: f32) -> u32 {
        let dir = if pad.ly < -0.6 {
            pad::UP
        } else if pad.ly > 0.6 {
            pad::DOWN
        } else if pad.lx < -0.6 {
            pad::LEFT
        } else if pad.lx > 0.6 {
            pad::RIGHT
        } else {
            0
        };
        if dir == 0 {
            self.held = None;
            return 0;
        }
        match self.held {
            Some((d, t)) if d == dir => {
                let t2 = t + dt;
                if t2 > 0.4 {
                    self.held = Some((d, 0.28));
                    dir
                } else {
                    self.held = Some((d, t2));
                    0
                }
            }
            _ => {
                self.held = Some((dir, 0.0));
                dir
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rebinding_swaps_conflicts() {
        let mut b = Bindings::default();
        // put Jump on E: Grab had E, so Grab gets Jump's old key (Space)
        let swapped = b.rebind(Action::Jump, 0, "KeyE");
        assert_eq!(swapped, Some(Action::Grab));
        assert_eq!(b.keys(Action::Jump)[0], "KeyE");
        assert_eq!(b.keys(Action::Grab)[0], "Space");
        // no key is bound twice
        let mut seen = HashSet::new();
        for a in Action::ALL {
            for k in b.keys(a) {
                if !k.is_empty() {
                    assert!(seen.insert(k.clone()), "{k} bound twice");
                }
            }
        }
        assert_eq!(b.action_for("Space"), Some(Action::Grab));
        assert_eq!(key_name("ShiftLeft"), "Left Shift");
    }

    #[test]
    fn keys_pad_and_touch_all_move() {
        let b = Bindings::default();
        let mut raw = RawInput::default();
        raw.press("KeyW");
        raw.press("KeyD");
        let c = controls(&raw, &b, &TouchPad::default(), 1.0, false, 1.0 / 60.0);
        let diag = std::f32::consts::FRAC_1_SQRT_2;
        assert!((c.mv.0 - diag).abs() < 1e-3 && (c.mv.1 - diag).abs() < 1e-3, "{:?}", c.mv);
        let mut raw =
            RawInput { pad: Pad { connected: true, ly: -1.0, held: pad::A, pressed: pad::A | pad::START, ..Default::default() }, ..Default::default() };
        let c = controls(&raw, &b, &TouchPad::default(), 1.0, false, 1.0 / 60.0);
        assert!(c.mv.1 > 0.99 && c.jump && c.jump_pressed && c.pause);
        raw.pad = Pad::default();
        let mut t = TouchPad::default();
        t.feed(&[Touch { id: 1, pos: (100.0, 300.0), phase: TouchPhase::Start }], 800.0, 400.0, true);
        t.feed(&[Touch { id: 1, pos: (100.0, 250.0), phase: TouchPhase::Move }], 800.0, 400.0, true);
        let c = controls(&raw, &b, &t, 1.0, false, 1.0 / 60.0);
        assert!(c.mv.1 > 0.85, "touch stick forward {:?}", c.mv);
        let (x, y, _) = TouchButton::Jump.place(800.0, 400.0);
        t.feed(&[Touch { id: 2, pos: (x, y), phase: TouchPhase::Start }], 800.0, 400.0, true);
        let c = controls(&raw, &b, &t, 1.0, false, 1.0 / 60.0);
        assert!(c.jump_pressed && c.jump);
    }
}
