//! Curved HUD text. The overlay can only draw upright lines, so wrapped lines are
//! rasterized onto a canvas and drawn as a picture.

use std::cell::RefCell;
use std::f32::consts::PI;
use std::sync::OnceLock;

use fontdue::{Font, FontSettings};
use pengvin_mod::overlay::Overlay;

use crate::dial::Spot;

const FONT_BYTES: &[u8] = include_bytes!("../assets/LiberationSans-Regular.ttf");

fn font() -> &'static Font {
    static FONT: OnceLock<Font> = OnceLock::new();
    FONT.get_or_init(|| Font::from_bytes(FONT_BYTES, FontSettings::default()).expect("Liberation Sans"))
}

struct Cached {
    key: String,
    id: u32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

thread_local! {
    static CACHE: RefCell<Vec<Cached>> = const { RefCell::new(Vec::new()) };
}

pub fn spot_angle(spot: Spot) -> f32 {
    match spot {
        Spot::Above => -PI / 2.0,
        Spot::Below => PI / 2.0,
        Spot::TopLeft => -3.0 * PI / 4.0,
        Spot::TopRight => -PI / 4.0,
        Spot::Left => PI,
        Spot::Right => 0.0,
        Spot::BottomLeft => 3.0 * PI / 4.0,
        Spot::BottomRight => PI / 4.0,
        Spot::Center => -PI / 2.0,
    }
}

pub fn rim(hw: f32, hh: f32, s: f32, corner_on: bool) -> f32 {
    if corner_on { hw.max(hh) } else { hw.max(hh) + 36.0 * s }
}

fn lower_spot(spot: Spot) -> bool {
    spot_angle(spot).sin() > 0.2
}

/// Baseline radius. The line sits just outside `rim + used`. Lower spots face the dial with the tops of the letters.
/// With the plate on, the gap is the bezel, so the plate covers the letters and a margin around them.
pub fn radius(rim: f32, s: f32, used: f32, th: f32, panel: bool, spot: Spot, loose: bool) -> f32 {
    let inner = rim + used;
    let gap = if panel { crate::dial::bezel(th, s) } else if loose { 10.0 * s } else { 5.0 * s };
    if lower_spot(spot) {
        inner + gap + th * 0.82
    } else {
        inner + gap + th * 0.22
    }
}

/// Outer edge of this wrapped line, measured from the centre. The next line on the same spot starts here.
pub fn outer(radius: f32, th: f32, s: f32, spot: Spot) -> f32 {
    let pad = crate::dial::bezel(th, s);
    if lower_spot(spot) {
        radius + th * 0.28 + pad
    } else {
        radius + th * 0.88 + pad
    }
}

/// Draw `text` along the arc for `spot`. `turn` is radians, positive clockwise.
/// Returns the line height used for stacking.
pub fn draw(
    o: &Overlay,
    text: &str,
    px: f32,
    color: [f32; 4],
    cx: f32,
    cy: f32,
    radius: f32,
    spot: Spot,
    turn: f32,
    panel: bool,
    panel_inner: f32,
    s: f32,
) -> f32 {
    let px = px.max(8.0);
    let th = px;
    if draw_canvas(o, text, px, color, cx, cy, radius, spot, turn, panel, panel_inner, s) {
        return th;
    }
    draw_fallback(o, text, px, color, cx, cy, radius, spot, turn);
    th
}

fn draw_canvas(
    o: &Overlay,
    text: &str,
    px: f32,
    color: [f32; 4],
    cx: f32,
    cy: f32,
    radius: f32,
    spot: Spot,
    turn: f32,
    panel: bool,
    panel_inner: f32,
    s: f32,
) -> bool {
    let key = format!(
        "{text}|{px:.2}|{radius:.2}|{panel_inner:.2}|{}|{turn:.4}|{panel}|{cx:.1}|{cy:.1}|{:.3},{:.3},{:.3},{:.3}|{s:.3}",
        spot as u8, color[0], color[1], color[2], color[3]
    );
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(hit) = cache.iter().find(|c| c.key == key) {
            return o.canvas_draw(hit.id, hit.x, hit.y, hit.w, hit.h, [1.0, 1.0, 1.0, 1.0]);
        }
        let Some(pic) = raster(text, px, color, cx, cy, radius, spot, turn, panel, panel_inner, s) else {
            return false;
        };
        let Some(id) = o.canvas_create(pic.w, pic.h) else {
            return false;
        };
        if !o.canvas_update(id, &pic.rgba, pic.w * 4) {
            o.canvas_destroy(id);
            return false;
        }
        let drawn = o.canvas_draw(id, pic.x, pic.y, pic.w as f32, pic.h as f32, [1.0, 1.0, 1.0, 1.0]);
        if cache.len() > 24 {
            for old in cache.drain(..) {
                o.canvas_destroy(old.id);
            }
        }
        cache.push(Cached { key, id, x: pic.x, y: pic.y, w: pic.w as f32, h: pic.h as f32 });
        drawn
    })
}

struct Picture {
    x: f32,
    y: f32,
    w: u32,
    h: u32,
    rgba: Vec<u8>,
}

fn raster(
    text: &str,
    px: f32,
    color: [f32; 4],
    cx: f32,
    cy: f32,
    radius: f32,
    spot: Spot,
    turn: f32,
    panel: bool,
    panel_inner: f32,
    s: f32,
) -> Option<Picture> {
    let font = font();
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return None;
    }
    let glyphs: Vec<_> = chars.iter().map(|&ch| font.rasterize(ch, px)).collect();
    let total: f32 = glyphs.iter().map(|(m, _)| m.advance_width).sum();
    let radius = radius.max(8.0);
    let arc = total / radius;
    let center = spot_angle(spot) + turn;
    let lower = center.sin() > 0.2;
    let dir = if lower { -1.0 } else { 1.0 };
    let mut angle = if lower { center + arc / 2.0 } else { center - arc / 2.0 };

    let bezel = crate::dial::bezel(px, s);
    let pad = px + bezel + 4.0 * s;
    let mut min_x = cx;
    let mut min_y = cy;
    let mut max_x = cx;
    let mut max_y = cy;
    let mut cursor = angle;
    for (metrics, _) in &glyphs {
        let mid = cursor + dir * (metrics.advance_width / 2.0) / radius;
        let x = cx + radius * mid.cos();
        let y = cy + radius * mid.sin();
        min_x = min_x.min(x - pad);
        min_y = min_y.min(y - pad);
        max_x = max_x.max(x + pad);
        max_y = max_y.max(y + pad);
        cursor += dir * metrics.advance_width / radius;
    }
    let a0 = if lower { center + arc / 2.0 } else { center - arc / 2.0 };
    let a1 = if lower { center - arc / 2.0 } else { center + arc / 2.0 };
    // Bezel past the first and last letters, so the plate wraps the ends of the line too.
    let end_pad = bezel / radius;
    let (a0, a1) = if lower { (a0 + end_pad, a1 - end_pad) } else { (a0 - end_pad, a1 + end_pad) };
    if panel {
        // The band starts on the speedometer, so the picture has to reach that rim and the outer bezel.
        let outer_edge = outer(radius, px, s, spot);
        for end in [a0, a1, center] {
            for reach in [panel_inner, outer_edge] {
                let x = cx + reach * end.cos();
                let y = cy + reach * end.sin();
                min_x = min_x.min(x - 2.0);
                min_y = min_y.min(y - 2.0);
                max_x = max_x.max(x + 2.0);
                max_y = max_y.max(y + 2.0);
            }
        }
    }
    let x0 = min_x.floor();
    let y0 = min_y.floor();
    let w = ((max_x.ceil() - x0) as u32).clamp(1, 1024);
    let h = ((max_y.ceil() - y0) as u32).clamp(1, 1024);
    let mut rgba = vec![0u8; (w * h * 4) as usize];

    if panel {
        paint_panel(&mut rgba, w, h, x0, y0, cx, cy, panel_inner, outer(radius, px, s, spot), a0, a1, lower);
    }

    let shadow = [0.0, 0.0, 0.0, 0.4 * color[3]];
    for (metrics, bitmap) in &glyphs {
        let mid = angle + dir * (metrics.advance_width / 2.0) / radius;
        let x = cx + radius * mid.cos();
        let y = cy + radius * mid.sin();
        let rot = if lower { mid - PI / 2.0 } else { mid + PI / 2.0 };
        for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0), (1.0, 2.0)] {
            blit_glyph(&mut rgba, w, h, x0, y0, x + dx * s, y + dy * s, rot, metrics, bitmap, shadow);
        }
        blit_glyph(&mut rgba, w, h, x0, y0, x, y, rot, metrics, bitmap, color);
        angle += dir * metrics.advance_width / radius;
    }
    Some(Picture { x: x0, y: y0, w, h, rgba })
}

fn paint_panel(
    rgba: &mut [u8],
    w: u32,
    h: u32,
    x0: f32,
    y0: f32,
    cx: f32,
    cy: f32,
    inner: f32,
    outer: f32,
    a0: f32,
    a1: f32,
    lower: bool,
) {
    let inner = inner.max(1.0);
    let outer = outer.max(inner + 1.0);
    for y in 0..h {
        for x in 0..w {
            let px_x = x0 + x as f32 + 0.5;
            let py = y0 + y as f32 + 0.5;
            let dx = px_x - cx;
            let dy = py - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist < inner || dist > outer {
                continue;
            }
            let ang = dy.atan2(dx);
            if !angle_on_arc(ang, a0, a1, lower) {
                continue;
            }
            blend(rgba, w, x, y, [0, 0, 0, 115]);
        }
    }
}

fn angle_on_arc(ang: f32, a0: f32, a1: f32, lower: bool) -> bool {
    let mut a = ang;
    let start = a0;
    let mut end = a1;
    // Keep the comparison on one turn.
    while a < start - PI {
        a += 2.0 * PI;
    }
    while a > start + PI {
        a -= 2.0 * PI;
    }
    if lower {
        // Lower arcs run from the left end down toward the right end, so the angle decreases.
        while end > start {
            end -= 2.0 * PI;
        }
        a <= start + 0.04 && a >= end - 0.04
    } else {
        while end < start {
            end += 2.0 * PI;
        }
        a >= start - 0.04 && a <= end + 0.04
    }
}

fn blit_glyph(
    rgba: &mut [u8],
    w: u32,
    h: u32,
    x0: f32,
    y0: f32,
    cx: f32,
    cy: f32,
    rot: f32,
    metrics: &fontdue::Metrics,
    bitmap: &[u8],
    color: [f32; 4],
) {
    if metrics.width == 0 || metrics.height == 0 {
        return;
    }
    let (sin, cos) = rot.sin_cos();
    let advance = metrics.advance_width;
    // Glyph box in letter space: x from the pen, y up from the baseline. The pen is centered on the arc point.
    let left = metrics.xmin as f32 - advance / 2.0;
    let bottom = metrics.ymin as f32;
    let right = left + metrics.width as f32;
    let top = bottom + metrics.height as f32;
    let corners = [(left, bottom), (right, bottom), (left, top), (right, top)];
    let mut min_x = f32::MAX;
    let mut min_y = f32::MAX;
    let mut max_x = f32::MIN;
    let mut max_y = f32::MIN;
    for (lx, ly) in corners {
        // Letter y grows upward; screen y grows downward.
        let sx = cx + lx * cos - (-ly) * sin;
        let sy = cy + lx * sin + (-ly) * cos;
        min_x = min_x.min(sx);
        min_y = min_y.min(sy);
        max_x = max_x.max(sx);
        max_y = max_y.max(sy);
    }
    let x_start = (min_x.floor() as i32).max(x0 as i32);
    let y_start = (min_y.floor() as i32).max(y0 as i32);
    let x_end = (max_x.ceil() as i32).min(x0 as i32 + w as i32);
    let y_end = (max_y.ceil() as i32).min(y0 as i32 + h as i32);
    for sy in y_start..y_end {
        for sx in x_start..x_end {
            let dx = sx as f32 + 0.5 - cx;
            let dy = sy as f32 + 0.5 - cy;
            // Inverse of the rotation above.
            let lx = dx * cos + dy * sin;
            let ly = -(-dx * sin + dy * cos);
            let gx = lx - left;
            let gy_up = ly - bottom;
            let gy = metrics.height as f32 - gy_up;
            if gx < 0.0 || gy < 0.0 || gx >= metrics.width as f32 || gy >= metrics.height as f32 {
                continue;
            }
            let cover = sample(bitmap, metrics.width, metrics.height, gx, gy);
            if cover == 0 {
                continue;
            }
            let a = ((cover as f32 / 255.0) * color[3] * 255.0).round() as u8;
            let px = (sx - x0 as i32) as u32;
            let py = (sy - y0 as i32) as u32;
            blend(
                rgba,
                w,
                px,
                py,
                [
                    (color[0] * 255.0).round() as u8,
                    (color[1] * 255.0).round() as u8,
                    (color[2] * 255.0).round() as u8,
                    a,
                ],
            );
        }
    }
}

fn sample(bitmap: &[u8], width: usize, height: usize, x: f32, y: f32) -> u8 {
    let x0 = x.floor() as isize;
    let y0 = y.floor() as isize;
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;
    let at = |ix: isize, iy: isize| -> f32 {
        if ix < 0 || iy < 0 || ix >= width as isize || iy >= height as isize {
            0.0
        } else {
            bitmap[iy as usize * width + ix as usize] as f32
        }
    };
    let top = at(x0, y0) * (1.0 - fx) + at(x0 + 1, y0) * fx;
    let bot = at(x0, y0 + 1) * (1.0 - fx) + at(x0 + 1, y0 + 1) * fx;
    (top * (1.0 - fy) + bot * fy).round() as u8
}

fn blend(rgba: &mut [u8], w: u32, x: u32, y: u32, src: [u8; 4]) {
    let i = ((y * w + x) * 4) as usize;
    let sa = src[3] as f32 / 255.0;
    if sa <= 0.0 {
        return;
    }
    let da = rgba[i + 3] as f32 / 255.0;
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 0.0 {
        return;
    }
    for c in 0..3 {
        let s = src[c] as f32 / 255.0;
        let d = rgba[i + c] as f32 / 255.0;
        rgba[i + c] = (((s * sa + d * da * (1.0 - sa)) / out_a) * 255.0).round() as u8;
    }
    rgba[i + 3] = (out_a * 255.0).round() as u8;
}

#[cfg(test)]
pub fn preview_rgba(text: &str, spot: Spot, panel: bool) -> (u32, u32, Vec<u8>) {
    let pic = raster(text, 18.0, [1.0, 1.0, 1.0, 0.95], 220.0, 220.0, 150.0, spot, 0.0, panel, 120.0, 1.0).unwrap();
    (pic.w, pic.h, pic.rgba)
}

fn draw_fallback(o: &Overlay, text: &str, px: f32, color: [f32; 4], cx: f32, cy: f32, radius: f32, spot: Spot, turn: f32) {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return;
    }
    let scale = {
        let (_, one) = o.measure("0", 1.0);
        if one > 0.0 { px / one } else { 1.0 }
    };
    let widths: Vec<f32> = chars.iter().map(|ch| o.measure(&ch.to_string(), scale).0).collect();
    let total: f32 = widths.iter().sum();
    let radius = radius.max(8.0);
    let arc = total / radius;
    let center = spot_angle(spot) + turn;
    let lower = center.sin() > 0.2;
    let dir = if lower { -1.0 } else { 1.0 };
    let mut angle = if lower { center + arc / 2.0 } else { center - arc / 2.0 };
    let (_, th) = o.measure("0", scale);
    for (ch, width) in chars.iter().zip(widths) {
        let mid = angle + dir * (width / 2.0) / radius;
        let x = cx + radius * mid.cos();
        let y = cy + radius * mid.sin() - th / 2.0;
        o.text(x, y, &ch.to_string(), scale, color, 1);
        angle += dir * width / radius;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapped_preview_has_ink_on_the_chosen_side() {
        let (w, h, rgba) = preview_rgba("Vapid Dominator", Spot::Above, true);
        assert!(w > 20 && h > 10);
        assert!(rgba.chunks(4).any(|p| p[3] > 20));
    }
}
