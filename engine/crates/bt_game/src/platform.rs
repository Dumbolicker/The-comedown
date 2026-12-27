//! The platform layer: a window on desktop or a canvas in the browser (both through winit), the wgpu renderer, sound
//! through cpal, controllers (gilrs on desktop, the Gamepad API in the browser), saves, pointer lock and fullscreen.
//! The game itself (`App`) only sees `RawInput` and hands back a frame, sound commands and requests.

use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};

use bt_engine::audio::{Command, Synth};
use bt_engine::render::Renderer;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use winit::application::ApplicationHandler;
#[cfg(not(target_arch = "wasm32"))]
use winit::dpi::LogicalSize;
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::PhysicalKey;
use winit::window::{CursorGrabMode, Fullscreen, Window, WindowId};

use crate::game::{App, RenderSync, Screen};
#[cfg(not(target_arch = "wasm32"))]
use crate::input::pad;
use crate::input::{RawInput, Touch, TouchPhase};

/// Sound: a cpal output stream whose callback owns the synthesizer and takes commands through a channel.
struct Audio {
    tx: Sender<Command>,
    _stream: cpal::Stream,
}

impl Audio {
    fn start() -> Result<Audio, String> {
        let host = cpal::default_host();
        let device = host.default_output_device().ok_or("no sound output device")?;
        let supported = device.default_output_config().map_err(|e| e.to_string())?;
        let config = supported.config();
        let channels = config.channels as usize;
        let (tx, rx) = channel::<Command>();
        let mut synth = Synth::new(config.sample_rate as f32);
        let mut stereo: Vec<f32> = Vec::new();
        let stream = device
            .build_output_stream::<f32, _, _>(
                config,
                move |out: &mut [f32], _| {
                    for cmd in rx.try_iter() {
                        synth.handle(cmd);
                    }
                    if channels == 2 {
                        synth.render(out);
                        return;
                    }
                    // other layouts: render stereo, then mix down or spread
                    let frames = out.len() / channels.max(1);
                    stereo.resize(frames * 2, 0.0);
                    synth.render(&mut stereo);
                    for f in 0..frames {
                        let (l, r) = (stereo[f * 2], stereo[f * 2 + 1]);
                        for c in 0..channels {
                            out[f * channels + c] = match (channels, c) {
                                (1, _) => (l + r) * 0.5,
                                (_, 0) => l,
                                (_, 1) => r,
                                _ => 0.0,
                            };
                        }
                    }
                },
                |e| eprintln!("sound: {e}"),
                None,
            )
            .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Audio { tx, _stream: stream })
    }

    fn send(&self, cmds: Vec<Command>) {
        for c in cmds {
            let _ = self.tx.send(c);
        }
    }
}

/// The key name the bindings use, from a winit key code ("KeyW", "Space", "ShiftLeft", like the browser's `code`).
fn key_code_name(key: PhysicalKey) -> Option<String> {
    match key {
        PhysicalKey::Code(code) => Some(format!("{code:?}")),
        PhysicalKey::Unidentified(_) => None,
    }
}

fn mouse_name(b: MouseButton) -> Option<&'static str> {
    match b {
        MouseButton::Left => Some("Mouse0"),
        MouseButton::Right => Some("Mouse1"),
        MouseButton::Middle => Some("Mouse2"),
        _ => None,
    }
}

pub struct Shell {
    app: App,
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    #[cfg(target_arch = "wasm32")]
    pending: std::rc::Rc<std::cell::RefCell<Option<Result<Renderer, String>>>>,
    raw: RawInput,
    last: f64,
    audio: Option<Audio>,
    audio_tried: bool,
    #[cfg(not(target_arch = "wasm32"))]
    gilrs: Option<gilrs::Gilrs>,
    pad_prev: u32,
    dpr: f32,
    size: (u32, u32),
    locked: bool,
    /// Seconds left to see whether the browser granted a pointer-lock request (it answers later, or never).
    lock_wait: f32,
    /// The browser refused the lock (a sandboxed frame, or too soon after leaving it): look by dragging with the right
    /// button until the next time play starts.
    lock_refused: bool,
    #[cfg(target_arch = "wasm32")]
    lock_hint_shown: bool,
    sync: RenderSync,
    fullscreen: bool,
}

impl Shell {
    pub fn new(app: App) -> Shell {
        Shell {
            app,
            window: None,
            renderer: None,
            #[cfg(target_arch = "wasm32")]
            pending: Default::default(),
            raw: RawInput::default(),
            last: bt_engine::clock::now(),
            audio: None,
            audio_tried: false,
            #[cfg(not(target_arch = "wasm32"))]
            gilrs: gilrs::Gilrs::new().ok(),
            pad_prev: 0,
            dpr: 1.0,
            size: (1, 1),
            locked: false,
            lock_wait: 0.0,
            lock_refused: false,
            #[cfg(target_arch = "wasm32")]
            lock_hint_shown: false,
            sync: RenderSync::default(),
            fullscreen: false,
        }
    }

    /// Sound starts on the first input in the browser (autoplay rules), at once on desktop.
    fn ensure_audio(&mut self) {
        if self.audio_tried {
            return;
        }
        self.audio_tried = true;
        match Audio::start() {
            Ok(a) => self.audio = Some(a),
            Err(e) => log(&format!("No sound: {e}")),
        }
    }

    fn poll_pad(&mut self) {
        let mut p = crate::input::Pad::default();
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(g) = &mut self.gilrs {
            use gilrs::{Axis, Button};
            while g.next_event().is_some() {}
            if let Some((_, gp)) = g.gamepads().find(|(_, gp)| gp.is_connected()) {
                p.connected = true;
                p.lx = gp.value(Axis::LeftStickX);
                p.ly = -gp.value(Axis::LeftStickY);
                p.rx = gp.value(Axis::RightStickX);
                p.ry = -gp.value(Axis::RightStickY);
                let trig = |b: Button| gp.button_data(b).map(|d| d.value()).unwrap_or(0.0);
                p.lt = trig(Button::LeftTrigger2);
                p.rt = trig(Button::RightTrigger2);
                let map = [
                    (Button::South, pad::A),
                    (Button::East, pad::B),
                    (Button::West, pad::X),
                    (Button::North, pad::Y),
                    (Button::LeftTrigger, pad::LB),
                    (Button::RightTrigger, pad::RB),
                    (Button::Select, pad::BACK),
                    (Button::Start, pad::START),
                    (Button::LeftThumb, pad::L3),
                    (Button::RightThumb, pad::R3),
                    (Button::DPadUp, pad::UP),
                    (Button::DPadDown, pad::DOWN),
                    (Button::DPadLeft, pad::LEFT),
                    (Button::DPadRight, pad::RIGHT),
                ];
                for (b, m) in map {
                    if gp.is_pressed(b) {
                        p.held |= m;
                    }
                }
                if p.lt > 0.5 {
                    p.held |= pad::LT;
                }
                if p.rt > 0.5 {
                    p.held |= pad::RT;
                }
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            web_pad(&mut p);
        }
        p.pressed = p.held & !self.pad_prev;
        self.pad_prev = p.held;
        if p.pressed != 0 {
            self.ensure_audio();
        }
        self.raw.pad = p;
    }

    fn set_lock(&mut self, on: bool) {
        let Some(w) = &self.window else { return };
        if on == self.locked {
            return;
        }
        if on {
            if cfg!(target_arch = "wasm32") {
                // the browser grants or refuses the lock later (or not at all): `frame` follows what it did, and the
                // browser hides the cursor itself while locked
                if self.lock_wait <= 0.0 && w.set_cursor_grab(CursorGrabMode::Locked).is_ok() {
                    self.lock_wait = 0.5;
                }
                return;
            }
            let ok = w.set_cursor_grab(CursorGrabMode::Locked).or_else(|_| w.set_cursor_grab(CursorGrabMode::Confined)).is_ok();
            if ok {
                w.set_cursor_visible(false);
                self.locked = true;
            }
        } else {
            let _ = w.set_cursor_grab(CursorGrabMode::None);
            if cfg!(not(target_arch = "wasm32")) {
                w.set_cursor_visible(true);
            }
            self.locked = false;
            self.lock_wait = 0.0;
        }
    }

    fn frame(&mut self, el: &ActiveEventLoop) {
        #[cfg(target_arch = "wasm32")]
        if self.renderer.is_none() {
            let ready = self.pending.borrow_mut().take();
            match ready {
                Some(Ok(r)) => self.renderer = Some(r),
                Some(Err(e)) => {
                    show_error(&format!("This browser can't run the game's graphics: {e}"));
                    return;
                }
                None => {}
            }
        }
        // the browser: measure the canvas each frame (CSS size times the pixel ratio); resize events can report
        // CSS pixels or arrive before the renderer exists
        #[cfg(target_arch = "wasm32")]
        if let Some(win) = &self.window {
            use winit::platform::web::WindowExtWebSys;
            if let Some(c) = win.canvas() {
                let ratio = web_sys::window().map(|w| w.device_pixel_ratio()).unwrap_or(1.0).clamp(1.0, 4.0);
                let pw = (c.client_width() as f64 * ratio).round().max(1.0) as u32;
                let ph = (c.client_height() as f64 * ratio).round().max(1.0) as u32;
                self.size = (pw, ph);
                self.dpr = ratio as f32;
            }
        }
        let now = bt_engine::clock::now();
        let dt = (now - self.last).clamp(0.0, 0.25) as f32;
        self.last = now;
        self.poll_pad();
        #[cfg(target_arch = "wasm32")]
        {
            let now_locked = web_pointer_locked();
            if self.locked && !now_locked {
                // the browser let go of the pointer (Esc): pause like losing focus
                self.locked = false;
                self.app.focus_lost();
            } else if self.lock_wait > 0.0 {
                if now_locked {
                    self.locked = true;
                    self.lock_wait = 0.0;
                } else {
                    self.lock_wait -= dt;
                    if self.lock_wait <= 0.0 {
                        self.lock_refused = true;
                        if !self.lock_hint_shown {
                            self.lock_hint_shown = true;
                            self.app.run.toast("Mouse look", "This page can't capture the mouse: hold the right button and drag to look.", 0x9ad0ff);
                        }
                    }
                }
            }
        }
        if self.app.screen != Screen::Play {
            self.lock_refused = false;
        }
        self.raw.pointer_locked = self.locked;
        let (w, h) = self.size;
        self.app.update(&self.raw, dt, w.max(1), h.max(1), self.dpr);
        self.raw.end_frame();
        let req = self.app.requests;
        if req.quit {
            el.exit();
            return;
        }
        if let Some(fs) = req.fullscreen
            && fs != self.fullscreen
            && let Some(win) = &self.window
        {
            win.set_fullscreen(if fs { Some(Fullscreen::Borderless(None)) } else { None });
            self.fullscreen = fs;
        }
        // native: lock as soon as play starts; the browser only allows it from a click (see `window_event`)
        if cfg!(not(target_arch = "wasm32")) || !req.pointer_lock {
            self.set_lock(req.pointer_lock);
        }
        if let Some(a) = &self.audio {
            a.send(self.app.take_audio());
        } else {
            self.app.take_audio();
        }
        if let Some(r) = &mut self.renderer {
            // a resize can arrive before the renderer exists (the browser starts it asynchronously)
            if (r.width, r.height) != self.size {
                r.resize(self.size.0, self.size.1);
            }
            self.app.hdr = r.hdr();
            self.app.sync_renderer(r, &mut self.sync);
            r.present(&self.app.frame());
        }
        let enabled = self.app.settings.auto_resolution && self.app.quality_override.is_none();
        self.app.governor.update(dt * 1000.0, dt, enabled);
        #[cfg(target_arch = "wasm32")]
        publish_state(&self.app, self.size, self.dpr, self.renderer.as_ref().map(|r| (r.width, r.height)));
    }
}

impl ApplicationHandler for Shell {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        #[allow(unused_mut)]
        let mut attrs = Window::default_attributes().with_title("Borrowed Time");
        #[cfg(not(target_arch = "wasm32"))]
        {
            attrs = attrs.with_inner_size(LogicalSize::new(1280.0, 720.0));
        }
        #[cfg(target_arch = "wasm32")]
        {
            use wasm_bindgen::JsCast;
            use winit::platform::web::WindowAttributesExtWebSys;
            let canvas = web_sys::window()
                .and_then(|w| w.document())
                .and_then(|d| d.get_element_by_id("bt-canvas"))
                .and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok());
            let append = canvas.is_none();
            attrs = attrs.with_canvas(canvas).with_append(append).with_prevent_default(true).with_focusable(true);
        }
        let window = match el.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(e) => {
                fatal(&format!("Couldn't open a window: {e}"));
                el.exit();
                return;
            }
        };
        self.dpr = window.scale_factor() as f32;
        let size = window.inner_size();
        self.size = (size.width.max(1), size.height.max(1));
        let mut desc = wgpu::InstanceDescriptor::new_with_display_handle_from_env(Box::new(el.owned_display_handle()));
        if cfg!(target_arch = "wasm32") {
            // WebGL2 everywhere; the renderer keeps to its limits
            desc.backends = wgpu::Backends::GL;
        }
        let instance = wgpu::Instance::new(desc);
        let surface = match instance.create_surface(window.clone()) {
            Ok(s) => s,
            Err(e) => {
                // on the web this is where a browser without WebGL2 stops
                fatal(&format!("This browser can't run the game's graphics: {e}"));
                el.exit();
                return;
            }
        };
        let (w, h) = self.size;
        #[cfg(not(target_arch = "wasm32"))]
        {
            match pollster::block_on(Renderer::new_for_surface(&instance, surface, w, h)) {
                Ok(r) => {
                    log(&format!("Graphics: {}", r.adapter()));
                    self.renderer = Some(r);
                }
                Err(e) => {
                    log(&format!("Couldn't start the graphics: {e}"));
                    el.exit();
                    return;
                }
            }
            self.ensure_audio();
        }
        #[cfg(target_arch = "wasm32")]
        {
            let pending = self.pending.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let r = Renderer::new_for_surface(&instance, surface, w, h).await;
                *pending.borrow_mut() = Some(r);
            });
        }
        window.request_redraw();
        self.window = Some(window);
        el.set_control_flow(if cfg!(target_arch = "wasm32") { ControlFlow::Wait } else { ControlFlow::Poll });
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                self.app.save_profile();
                self.app.save_settings();
                el.exit();
            }
            WindowEvent::Resized(s) => {
                self.size = (s.width.max(1), s.height.max(1));
                if let Some(r) = &mut self.renderer {
                    r.resize(self.size.0, self.size.1);
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.dpr = scale_factor as f32;
            }
            WindowEvent::Focused(false) => {
                self.app.focus_lost();
                self.raw.held.clear();
                self.set_lock(false);
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let Some(name) = key_code_name(event.physical_key) else { return };
                if event.state == ElementState::Pressed {
                    self.ensure_audio();
                    if event.repeat {
                        return;
                    }
                    if self.app.menu.capture.is_some() {
                        crate::menu::capture_key(&mut self.app, &name);
                        return;
                    }
                    if name == "F11" {
                        self.app.settings.fullscreen = !self.fullscreen;
                        self.app.requests.fullscreen = Some(!self.fullscreen);
                        if let Some(win) = &self.window {
                            win.set_fullscreen(if self.fullscreen { None } else { Some(Fullscreen::Borderless(None)) });
                            self.fullscreen = !self.fullscreen;
                        }
                        return;
                    }
                    self.raw.press(&name);
                } else {
                    self.raw.release(&name);
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let Some(name) = mouse_name(button) else { return };
                if state == ElementState::Pressed {
                    self.ensure_audio();
                    if self.app.menu.capture.is_some() {
                        crate::menu::capture_key(&mut self.app, name);
                        return;
                    }
                    // the browser only grants pointer lock from inside a click; if it refused, clicks are clicks again
                    if self.app.screen == Screen::Play && !self.locked && !self.lock_refused {
                        self.set_lock(true);
                        if cfg!(target_arch = "wasm32") {
                            return; // this click only grabs the mouse
                        }
                    }
                    self.raw.press(name);
                } else {
                    self.raw.release(name);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let at = (position.x as f32 / self.dpr, position.y as f32 / self.dpr);
                // without the lock, dragging with the right button held looks around
                if !self.locked
                    && self.raw.held.contains("Mouse1")
                    && let Some(was) = self.raw.cursor
                {
                    self.raw.drag_delta.0 += at.0 - was.0;
                    self.raw.drag_delta.1 += at.1 - was.1;
                }
                self.raw.cursor = Some(at);
            }
            WindowEvent::CursorLeft { .. } => {
                self.raw.cursor = None;
            }
            WindowEvent::MouseWheel { delta, .. } => {
                self.raw.scroll += match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 60.0,
                };
            }
            WindowEvent::Touch(t) => {
                self.ensure_audio();
                let phase = match t.phase {
                    winit::event::TouchPhase::Started => TouchPhase::Start,
                    winit::event::TouchPhase::Moved => TouchPhase::Move,
                    _ => TouchPhase::End,
                };
                self.raw.touches.push(Touch { id: t.id, pos: (t.location.x as f32 / self.dpr, t.location.y as f32 / self.dpr), phase });
            }
            WindowEvent::RedrawRequested => {
                self.frame(el);
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            _ => {}
        }
    }

    fn device_event(&mut self, _el: &ActiveEventLoop, _id: DeviceId, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta } = event
            && self.locked
        {
            self.raw.mouse_delta.0 += delta.0 as f32;
            self.raw.mouse_delta.1 += delta.1 as f32;
        }
    }

    fn about_to_wait(&mut self, _el: &ActiveEventLoop) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }
}

fn log(msg: &str) {
    #[cfg(not(target_arch = "wasm32"))]
    eprintln!("{msg}");
    #[cfg(target_arch = "wasm32")]
    web_sys::console::log_1(&msg.into());
}

/// Desktop: open the window and play.
#[cfg(not(target_arch = "wasm32"))]
pub fn run_native() {
    let store = crate::save::FileStore { dir: crate::save::FileStore::default_dir() };
    let seed = (bt_engine::clock::now() * 1000.0) as u64 ^ std::process::id() as u64;
    let app = App::new(Box::new(store), false, false, seed);
    let el = match EventLoop::new() {
        Ok(el) => el,
        Err(e) => {
            eprintln!("Couldn't start: {e}");
            std::process::exit(1);
        }
    };
    let mut shell = Shell::new(app);
    if let Err(e) = el.run_app(&mut shell) {
        eprintln!("{e}");
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use std::cell::RefCell;

    use wasm_bindgen::prelude::*;

    use super::*;

    thread_local! {
        static STATE: RefCell<String> = const { RefCell::new(String::new()) };
        static NEXT: RefCell<f64> = const { RefCell::new(0.0) };
    }

    /// Starts the game in the page's `#bt-canvas`.
    #[wasm_bindgen(start)]
    pub fn start() {
        console_error_panic_hook::set_once();
        let touch = web_sys::window().map(|w| w.navigator().max_touch_points() > 0).unwrap_or(false);
        let seed = js_sys::Math::random().to_bits() ^ (bt_engine::clock::now() * 1000.0) as u64;
        let app = App::new(Box::new(crate::save::WebStore), touch, true, seed);
        let el = match EventLoop::new() {
            Ok(el) => el,
            Err(e) => {
                super::show_error(&format!("Couldn't start: {e}"));
                return;
            }
        };
        use winit::platform::web::EventLoopExtWebSys;
        el.spawn_app(Shell::new(app));
    }

    /// The game's state as JSON, for automated tests in the browser.
    #[wasm_bindgen]
    pub fn bt_state() -> String {
        STATE.with(|s| s.borrow().clone())
    }

    pub(super) fn publish(app: &App, size: (u32, u32), dpr: f32, surface: Option<(u32, u32)>) {
        let now = bt_engine::clock::now();
        let due = NEXT.with(|n| {
            let mut n = n.borrow_mut();
            if now >= *n {
                *n = now + 0.25;
                true
            } else {
                false
            }
        });
        if !due {
            return;
        }
        let p = app.player.pos;
        let s = format!(
            r#"{{"size":[{},{}],"dpr":{:.2},"surface":"{:?}","sel":{},"screen":"{:?}","clock":{:.2},"chaos":{},"stars":{},"fps":{:.1},"player":[{:.2},{:.2},{:.2}],"people":{},"stashes":{},"render_scale":{:.2},"device":"{:?}","yaw":{:.3},"toasts":{}}}"#,
            size.0,
            size.1,
            dpr,
            surface,
            app.menu.sel,
            app.screen,
            app.run.clock,
            app.run.points,
            app.run.stars(),
            app.fps,
            p.x,
            p.y,
            p.z,
            app.people.list.iter().filter(|q| !q.gone).count(),
            app.run.stashes.len(),
            app.quality().render_scale,
            app.device,
            app.player.look_yaw,
            app.run.toasts.len(),
        );
        STATE.with(|st| *st.borrow_mut() = s);
    }
}

#[cfg(target_arch = "wasm32")]
fn publish_state(app: &App, size: (u32, u32), dpr: f32, surface: Option<(u32, u32)>) {
    web::publish(app, size, dpr, surface);
}

/// A failure the player has to see: on the web it takes the place of the loading screen, on the desktop it is logged.
fn fatal(msg: &str) {
    #[cfg(target_arch = "wasm32")]
    show_error(msg);
    #[cfg(not(target_arch = "wasm32"))]
    log(msg);
}

#[cfg(target_arch = "wasm32")]
fn show_error(msg: &str) {
    log(msg);
    let Some(doc) = web_sys::window().and_then(|w| w.document()) else { return };
    if let Some(loading) = doc.get_element_by_id("bt-loading") {
        loading.remove();
    }
    if let Some(el) = doc.get_element_by_id("bt-error") {
        el.set_text_content(Some(msg));
        let _ = el.set_attribute("style", "display:flex");
    }
}

#[cfg(target_arch = "wasm32")]
fn web_pointer_locked() -> bool {
    web_sys::window().and_then(|w| w.document()).and_then(|d| d.pointer_lock_element()).is_some()
}

/// The first connected pad in the browser's standard mapping (the same bit order as `pad`).
#[cfg(target_arch = "wasm32")]
fn web_pad(p: &mut crate::input::Pad) {
    use wasm_bindgen::JsCast;
    let Some(nav) = web_sys::window().map(|w| w.navigator()) else { return };
    let Ok(list) = nav.get_gamepads() else { return };
    for v in list.iter() {
        let Ok(gp) = v.dyn_into::<web_sys::Gamepad>() else { continue };
        if !gp.connected() {
            continue;
        }
        p.connected = true;
        let axes: Vec<f32> = gp.axes().iter().map(|a| a.as_f64().unwrap_or(0.0) as f32).collect();
        let ax = |i: usize| axes.get(i).copied().unwrap_or(0.0);
        p.lx = ax(0);
        p.ly = ax(1);
        p.rx = ax(2);
        p.ry = ax(3);
        for (i, b) in gp.buttons().iter().enumerate().take(16) {
            let Ok(b) = b.dyn_into::<web_sys::GamepadButton>() else { continue };
            if i == 6 {
                p.lt = b.value() as f32;
            }
            if i == 7 {
                p.rt = b.value() as f32;
            }
            if b.pressed() {
                p.held |= 1 << i;
            }
        }
        break;
    }
}
