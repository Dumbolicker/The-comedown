//! The 2D layer for menus and the HUD: coloured quads, circles and text. Text comes from a small font (a subset of
//! DejaVu Sans Bold, see `assets/ui-font-LICENSE.txt`) rasterized on demand into one atlas texture.
//!
//! Coordinates are logical pixels (like CSS pixels): `scale` maps them to real pixels, so the same layout works on a
//! phone and a 4K monitor.

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};

const FONT: &[u8] = include_bytes!("../assets/ui-font.ttf");
pub const ATLAS_SIZE: u32 = 1024;

/// One UI vertex: position in real pixels, atlas UV and an sRGB colour.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug)]
pub struct UiVertex {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
    pub color: [u8; 4],
}

/// An sRGB colour with alpha.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

impl Rgba {
    pub const WHITE: Rgba = Rgba(255, 255, 255, 255);
    pub const BLACK: Rgba = Rgba(0, 0, 0, 255);
    pub const fn hex(h: u32) -> Rgba {
        Rgba((h >> 16) as u8, (h >> 8) as u8, h as u8, 255)
    }
    pub const fn hexa(h: u32, a: u8) -> Rgba {
        Rgba((h >> 16) as u8, (h >> 8) as u8, h as u8, a)
    }
    pub fn alpha(self, a: f32) -> Rgba {
        Rgba(self.0, self.1, self.2, (self.3 as f32 * a.clamp(0.0, 1.0)) as u8)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy)]
struct Glyph {
    uv: [f32; 4],
    w: f32,
    h: f32,
    xmin: f32,
    ymin: f32,
    advance: f32,
}

struct Atlas {
    pixels: Vec<u8>,
    x: u32,
    y: u32,
    row_h: u32,
    version: u64,
}

impl Atlas {
    fn new() -> Self {
        let mut pixels = vec![0u8; (ATLAS_SIZE * ATLAS_SIZE) as usize];
        // a 4x4 white block at the origin for solid fills
        for y in 0..4 {
            for x in 0..4 {
                pixels[(y * ATLAS_SIZE + x) as usize] = 255;
            }
        }
        Self { pixels, x: 6, y: 0, row_h: 6, version: 1 }
    }

    fn place(&mut self, w: u32, h: u32) -> Option<(u32, u32)> {
        if self.x + w + 1 > ATLAS_SIZE {
            self.y += self.row_h + 1;
            self.x = 0;
            self.row_h = 0;
        }
        if self.y + h + 1 > ATLAS_SIZE {
            return None;
        }
        let at = (self.x, self.y);
        self.x += w + 1;
        self.row_h = self.row_h.max(h);
        Some(at)
    }
}

pub struct Ui {
    pub verts: Vec<UiVertex>,
    /// Real pixels per logical pixel.
    pub scale: f32,
    /// Output size in real pixels.
    pub px_w: f32,
    pub px_h: f32,
    font: fontdue::Font,
    glyphs: HashMap<(char, u16), Glyph>,
    atlas: Atlas,
}

impl Default for Ui {
    fn default() -> Self {
        Self::new()
    }
}

impl Ui {
    pub fn new() -> Self {
        let font = fontdue::Font::from_bytes(FONT, fontdue::FontSettings::default()).expect("the bundled UI font parses");
        Self { verts: Vec::with_capacity(8192), scale: 1.0, px_w: 1.0, px_h: 1.0, font, glyphs: HashMap::new(), atlas: Atlas::new() }
    }

    /// Starts a frame of `px_w` x `px_h` real pixels at `scale` real pixels per logical pixel.
    pub fn begin(&mut self, px_w: u32, px_h: u32, scale: f32) {
        self.verts.clear();
        self.px_w = px_w as f32;
        self.px_h = px_h as f32;
        self.scale = scale.max(0.25);
    }

    /// Logical width and height of the screen.
    pub fn w(&self) -> f32 {
        self.px_w / self.scale
    }
    pub fn h(&self) -> f32 {
        self.px_h / self.scale
    }

    /// The atlas pixels (R8, `ATLAS_SIZE` square) and a version number that changes when glyphs are added.
    pub fn atlas(&self) -> (&[u8], u64) {
        (&self.atlas.pixels, self.atlas.version)
    }

    fn quad(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, uv: [f32; 4], c: Rgba) {
        let color = [c.0, c.1, c.2, c.3];
        let v = |x: f32, y: f32, u: f32, w: f32| UiVertex { pos: [x, y], uv: [u, w], color };
        let (a, b, cc, d) = (v(x0, y0, uv[0], uv[1]), v(x1, y0, uv[2], uv[1]), v(x1, y1, uv[2], uv[3]), v(x0, y1, uv[0], uv[3]));
        self.verts.extend_from_slice(&[a, b, cc, a, cc, d]);
    }

    const SOLID: [f32; 4] = [1.0 / ATLAS_SIZE as f32, 1.0 / ATLAS_SIZE as f32, 3.0 / ATLAS_SIZE as f32, 3.0 / ATLAS_SIZE as f32];

    /// A filled rectangle in logical pixels.
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: Rgba) {
        if c.3 == 0 || w <= 0.0 || h <= 0.0 {
            return;
        }
        let s = self.scale;
        self.quad(x * s, y * s, (x + w) * s, (y + h) * s, Self::SOLID, c);
    }

    /// A rectangle outline `t` logical pixels thick.
    pub fn frame(&mut self, x: f32, y: f32, w: f32, h: f32, t: f32, c: Rgba) {
        self.rect(x, y, w, t, c);
        self.rect(x, y + h - t, w, t, c);
        self.rect(x, y + t, t, h - 2.0 * t, c);
        self.rect(x + w - t, y + t, t, h - 2.0 * t, c);
    }

    /// A filled triangle (logical pixels).
    pub fn tri(&mut self, a: [f32; 2], b: [f32; 2], c: [f32; 2], col: Rgba) {
        let s = self.scale;
        let color = [col.0, col.1, col.2, col.3];
        let uv = [2.0 / ATLAS_SIZE as f32, 2.0 / ATLAS_SIZE as f32];
        for p in [a, b, c] {
            self.verts.push(UiVertex { pos: [p[0] * s, p[1] * s], uv, color });
        }
    }

    /// A filled circle, or a ring when `inner` > 0.
    pub fn circle(&mut self, cx: f32, cy: f32, r: f32, inner: f32, c: Rgba) {
        let n = ((r * self.scale).sqrt() * 4.0).clamp(12.0, 64.0) as usize;
        for k in 0..n {
            let a0 = std::f32::consts::TAU * k as f32 / n as f32;
            let a1 = std::f32::consts::TAU * (k + 1) as f32 / n as f32;
            let (o0, o1) = ([cx + r * a0.cos(), cy + r * a0.sin()], [cx + r * a1.cos(), cy + r * a1.sin()]);
            if inner <= 0.0 {
                self.tri([cx, cy], o0, o1, c);
            } else {
                let (i0, i1) = ([cx + inner * a0.cos(), cy + inner * a0.sin()], [cx + inner * a1.cos(), cy + inner * a1.sin()]);
                self.tri(i0, o0, o1, c);
                self.tri(i0, o1, i1, c);
            }
        }
    }

    /// A line segment `t` logical pixels thick.
    pub fn line(&mut self, a: [f32; 2], b: [f32; 2], t: f32, c: Rgba) {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = (dx * dx + dy * dy).sqrt().max(1e-4);
        let (nx, ny) = (-dy / len * t * 0.5, dx / len * t * 0.5);
        let p = [[a[0] + nx, a[1] + ny], [b[0] + nx, b[1] + ny], [b[0] - nx, b[1] - ny], [a[0] - nx, a[1] - ny]];
        self.tri(p[0], p[1], p[2], c);
        self.tri(p[0], p[2], p[3], c);
    }

    fn glyph(&mut self, ch: char, px: u16) -> Option<Glyph> {
        if let Some(g) = self.glyphs.get(&(ch, px)) {
            return Some(*g);
        }
        let idx = self.font.lookup_glyph_index(ch);
        if idx == 0 && ch != ' ' {
            return None;
        }
        let (m, bitmap) = self.font.rasterize_indexed(idx, px as f32);
        let (w, h) = (m.width as u32, m.height as u32);
        let (ax, ay) = if w > 0 && h > 0 {
            let Some(at) = self.atlas.place(w, h) else {
                // full: start over (rare; only after very many sizes)
                self.atlas = Atlas::new();
                self.glyphs.clear();
                return self.glyph(ch, px);
            };
            for row in 0..h {
                let dst = ((at.1 + row) * ATLAS_SIZE + at.0) as usize;
                self.atlas.pixels[dst..dst + w as usize].copy_from_slice(&bitmap[(row * w) as usize..((row + 1) * w) as usize]);
            }
            self.atlas.version += 1;
            at
        } else {
            (0, 0)
        };
        let s = ATLAS_SIZE as f32;
        let g = Glyph {
            uv: [ax as f32 / s, ay as f32 / s, (ax + w) as f32 / s, (ay + h) as f32 / s],
            w: w as f32,
            h: h as f32,
            xmin: m.xmin as f32,
            ymin: m.ymin as f32,
            advance: m.advance_width,
        };
        self.glyphs.insert((ch, px), g);
        Some(g)
    }

    fn px_size(&self, size: f32) -> u16 {
        (size * self.scale).round().clamp(6.0, 200.0) as u16
    }

    /// Width of `text` at `size` (logical pixels).
    pub fn text_width(&mut self, size: f32, text: &str) -> f32 {
        let px = self.px_size(size);
        let mut w = 0.0;
        for ch in text.chars() {
            if let Some(g) = self.glyph(ch, px) {
                w += g.advance;
            }
        }
        w / self.scale
    }

    /// Draws `text` with its top at `y`, aligned on `x`. Returns the width drawn (logical pixels).
    pub fn text(&mut self, x: f32, y: f32, size: f32, c: Rgba, text: &str, align: Align) -> f32 {
        let px = self.px_size(size);
        let width = self.text_width(size, text);
        let x0 = match align {
            Align::Left => x,
            Align::Center => x - width * 0.5,
            Align::Right => x - width,
        } * self.scale;
        let ascent = self.font.horizontal_line_metrics(px as f32).map(|m| m.ascent).unwrap_or(px as f32 * 0.8);
        let baseline = (y * self.scale + ascent).round();
        let mut pen = x0.round();
        for ch in text.chars() {
            let Some(g) = self.glyph(ch, px) else { continue };
            if g.w > 0.0 {
                let gx = pen + g.xmin;
                let gy = baseline - g.ymin - g.h;
                self.quad(gx, gy, gx + g.w, gy + g.h, g.uv, c);
            }
            pen += g.advance;
        }
        width
    }

    /// Text with a soft dark shadow underneath, for reading over the 3D world.
    pub fn text_shadow(&mut self, x: f32, y: f32, size: f32, c: Rgba, text: &str, align: Align) -> f32 {
        let off = (size * 0.06).max(1.0);
        self.text(x + off, y + off, size, Rgba(0, 0, 0, (c.3 as f32 * 0.55) as u8), text, align);
        self.text(x, y, size, c, text, align)
    }

    /// Breaks `text` into lines no wider than `max_w`, then draws them. Returns the height used.
    pub fn paragraph(&mut self, x: f32, y: f32, size: f32, max_w: f32, c: Rgba, text: &str, align: Align) -> f32 {
        let line_h = size * 1.3;
        let lines = self.wrap(size, max_w, text);
        for (i, l) in lines.iter().enumerate() {
            self.text(x, y + i as f32 * line_h, size, c, l, align);
        }
        lines.len() as f32 * line_h
    }

    /// The height `paragraph` would use, without drawing anything.
    pub fn paragraph_height(&mut self, size: f32, max_w: f32, text: &str) -> f32 {
        self.wrap(size, max_w, text).len() as f32 * size * 1.3
    }

    /// The largest size up to `size` at which `text` fits on one line `max_w` wide.
    pub fn fit_size(&mut self, size: f32, max_w: f32, text: &str) -> f32 {
        let w = self.text_width(size, text);
        if w <= max_w || w <= 0.0 { size } else { (size * max_w / w).floor() }
    }

    /// `text` broken into lines no wider than `max_w` (at word boundaries; `\n` starts a new line).
    pub fn wrap(&mut self, size: f32, max_w: f32, text: &str) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        for para in text.split('\n') {
            let mut cur = String::new();
            for word in para.split(' ') {
                let trial = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
                if self.text_width(size, &trial) > max_w && !cur.is_empty() {
                    lines.push(std::mem::take(&mut cur));
                    cur = word.to_string();
                } else {
                    cur = trial;
                }
            }
            lines.push(cur);
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_lays_out_and_fills_the_atlas() {
        let mut ui = Ui::new();
        ui.begin(800, 600, 2.0);
        let w = ui.text(10.0, 10.0, 20.0, Rgba::WHITE, "Borrowed Time Ð 250 ★", Align::Left);
        assert!(w > 100.0 && w < 400.0, "width {w}");
        // every visible glyph is two triangles
        let visible = "BorrowedTimeÐ250★".chars().count();
        assert_eq!(ui.verts.len(), visible * 6);
        let (pixels, version) = ui.atlas();
        assert!(version > 1);
        assert!(pixels.iter().filter(|&&p| p > 128).count() > 500);
        // wider text measures wider; a missing glyph is skipped, not a panic
        assert!(ui.text_width(20.0, "WWWW") > ui.text_width(20.0, "iiii"));
        ui.text(0.0, 0.0, 12.0, Rgba::WHITE, "\u{1F600}", Align::Left);
    }
}
