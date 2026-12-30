//! What the speedometer looks like. Knows nothing about the game: a speed goes in, shapes come out.

use std::f32::consts::PI;

use pengvin_mod::overlay::Overlay;

const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 0.95];
const GREY: [f32; 4] = [0.8, 0.8, 0.8, 0.9];
const RED: [f32; 4] = [0.95, 0.2, 0.15, 0.95];
const NEEDLE: [f32; 4] = [1.0, 0.35, 0.1, 1.0];

/// The speed near the game's compass.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Compass {
    #[default]
    Off,
    Digital,
    Wheel,
}

impl Compass {
    pub fn from_choice(i: u32) -> Self {
        match i {
            1 => Self::Digital,
            2 => Self::Wheel,
            _ => Self::Off,
        }
    }
}

pub struct Units {
    pub name: &'static str,
    pub per_ms: f32,
    max: f32,
    red: f32,
    /// Between two numbers on the corner dial. Four ticks to each.
    dial_step: f32,
    /// Between two numbers on the wheel. Four ticks to each.
    wheel_step: f32,
}

pub const MPH: Units = Units { name: "MPH", per_ms: 2.236_936, max: 160.0, red: 140.0, dial_step: 20.0, wheel_step: 10.0 };
pub const KMH: Units = Units { name: "KM/H", per_ms: 3.6, max: 280.0, red: 220.0, dial_step: 40.0, wheel_step: 20.0 };

pub fn units(kmh: bool) -> &'static Units {
    if kmh { &KMH } else { &MPH }
}

fn alpha(c: [f32; 4], a: f32) -> [f32; 4] {
    [c[0], c[1], c[2], c[3] * a]
}

/// Text scale that gives a line `h` pixels high (at 1080p; `s` is the picture's size against that).
fn px(o: &Overlay, s: f32, h: f32) -> f32 {
    let (_, one) = o.measure("0", 1.0);
    if one > 0.0 { h * s / one } else { s }
}

/// Text with a soft edge, readable on a bright sky. `align` is 0 left, 1 centre, 2 right.
fn sky_text_at(o: &Overlay, x: f32, y: f32, t: &str, scale: f32, c: [f32; 4], s: f32, align: i32) {
    for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0), (1.0, 2.0)] {
        o.text(x + dx * s, y + dy * s, t, scale, [0.0, 0.0, 0.0, 0.4 * c[3]], align);
    }
    o.text(x, y, t, scale, c, align);
}

/// Text with a soft edge, readable on a bright sky.
fn sky_text(o: &Overlay, x: f32, y: f32, t: &str, scale: f32, c: [f32; 4], s: f32) {
    sky_text_at(o, x, y, t, scale, c, s, 1);
}

/// Where a readout can sit: around the dial, or around the bottom-right speed when the dial is off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Above,
    Below,
    TopLeft,
    TopRight,
    Left,
    Right,
    BottomLeft,
    BottomRight,
    /// Middle of the bottom-right speed block. Used when the round dial is off.
    Center,
}

impl Spot {
    pub fn from_choice(i: u32) -> Self {
        match i {
            1 => Self::Below,
            2 => Self::TopLeft,
            3 => Self::TopRight,
            4 => Self::Left,
            5 => Self::Right,
            6 => Self::BottomLeft,
            7 => Self::BottomRight,
            8 => Self::Center,
            _ => Self::Above,
        }
    }

    /// The round dial has no centre slot for these lines, so Centre falls back to Above.
    pub fn around_dial(self, corner_on: bool) -> Self {
        if corner_on && self == Self::Center { Self::Above } else { self }
    }
}

/// Dropdown labels for [`Spot`], in the same order.
pub const SPOTS: [&str; 9] =
    ["Above", "Below", "Top left", "Top right", "Left", "Right", "Bottom left", "Bottom right", "Center"];

/// Default bottom-right speed spot: the middle of the block, same as before.
#[cfg_attr(not(test), allow(dead_code))]
pub const SPEED_SPOT: u32 = 8;
pub const SPEED_SIZE: f32 = 28.0;
/// Dial-off slots. Spot 1 is the top line, and each later spot sits below it.
pub const SLOTS: [&str; 8] = ["Spot 1", "Spot 2", "Spot 3", "Spot 4", "Spot 5", "Spot 6", "Spot 7", "Spot 8"];
pub const SLOT_COUNT: u32 = 8;

/// One piece of HUD text and the spot it was assigned.
#[derive(Clone, Copy)]
pub struct Extra<'a> {
    pub text: &'a str,
    pub size: f32,
    pub color: [f32; 4],
    pub spot: Spot,
    /// Dial-off slot, 0 for Spot 1. Ignored while the dial is on.
    pub slot: u32,
    /// Pixels at 1080p. Positive moves the line right.
    pub ox: f32,
    /// Pixels at 1080p. Positive moves the line down.
    pub oy: f32,
}

pub const OFFSET_MIN: i64 = -120;
pub const OFFSET_MAX: i64 = 120;

pub const NAME_SIZE: f32 = 16.0;
pub const MODEL_SIZE: f32 = 13.0;
pub const GEAR_SIZE: f32 = 18.0;
pub const CRUISE_SIZE: f32 = 16.0;

/// Margin around a line, scaled with that line's height. This is the bezel outside the letters.
pub fn bezel(th: f32, s: f32) -> f32 {
    (th * 0.28).max(4.0 * s)
}

/// Height of the see-through plate for a line of height `th`, including the bezel on both sides.
pub fn plate_size(th: f32, s: f32) -> f32 {
    th + 2.0 * bezel(th, s)
}
pub const NAME_COLOR: [f32; 4] = WHITE;
pub const MODEL_COLOR: [f32; 4] = GREY;
pub const GEAR_COLOR: [f32; 4] = WHITE;
pub const CRUISE_COLOR: [f32; 4] = WHITE;

/// Dial centre and radius, or the bottom-right speed block when the dial is off.
fn anchor(o: &Overlay, corner_on: bool) -> (f32, f32, f32, f32, f32) {
    let s = o.height / 1080.0;
    if corner_on {
        let r = 120.0 * s;
        (o.width - 60.0 * s - r, o.height - 70.0 * s - r, r, r, s)
    } else {
        let hw = 70.0 * s;
        let hh = 28.0 * s;
        (o.width - 60.0 * s - hw, o.height - 70.0 * s - hh, hw, hh, s)
    }
}

fn panel(o: &Overlay, x: f32, y: f32, w: f32, h: f32, align: i32, s: f32) {
    let (left, top, width, height) = panel_box(x, y, w, h, align, s);
    o.rect(left, top, width, height, [0.0, 0.0, 0.0, 0.45], bezel(h, s));
}

fn panel_box(x: f32, y: f32, w: f32, h: f32, align: i32, s: f32) -> (f32, f32, f32, f32) {
    let pad = bezel(h, s);
    let left = match align {
        0 => x - pad,
        2 => x - w - pad,
        _ => x - w / 2.0 - pad,
    };
    (left, y - pad, w + 2.0 * pad, h + 2.0 * pad)
}

/// Grow the plate toward the speedometer until it touches the rim.
fn panel_touching(o: &Overlay, x: f32, y: f32, w: f32, h: f32, align: i32, s: f32, cx: f32, cy: f32, rim: f32) {
    let (mut left, mut top, width, height) = panel_box(x, y, w, h, align, s);
    let mut right = left + width;
    let mut bottom = top + height;
    let qx = cx.clamp(left, right);
    let qy = cy.clamp(top, bottom);
    let dx = qx - cx;
    let dy = qy - cy;
    let dist = (dx * dx + dy * dy).sqrt();
    if dist > rim && dist > 0.0 {
        let tx = cx + dx * rim / dist;
        let ty = cy + dy * rim / dist;
        left = left.min(tx);
        right = right.max(tx);
        top = top.min(ty);
        bottom = bottom.max(ty);
    }
    o.rect(left, top, right - left, bottom - top, [0.0, 0.0, 0.0, 0.45], bezel(h, s));
}

fn spot_origin_gap(spot: Spot, cx: f32, cy: f32, hw: f32, hh: f32, gap: f32) -> (f32, f32, i32, f32) {
    match spot {
        Spot::Above => (cx, cy - hh - gap, 1, -1.0),
        Spot::Below => (cx, cy + hh + gap, 1, 1.0),
        Spot::TopLeft => (cx - hw - gap, cy - hh - gap, 2, 1.0),
        Spot::TopRight => (cx + hw + gap, cy - hh - gap, 0, 1.0),
        Spot::Left => (cx - hw - gap, cy, 2, 1.0),
        Spot::Right => (cx + hw + gap, cy, 0, 1.0),
        Spot::BottomLeft => (cx - hw - gap, cy + hh + gap, 2, 1.0),
        Spot::BottomRight => (cx + hw + gap, cy + hh + gap, 0, 1.0),
        Spot::Center => (cx, cy, 1, 1.0),
    }
}

/// Gap from the speedometer to the first line. The round dial keeps the old gap. With the dial off, the lines sit a little farther apart.
fn line_gap(corner_on: bool, ring: bool, th: f32, s: f32) -> f32 {
    if ring {
        bezel(th, s)
    } else if corner_on {
        18.0 * s
    } else {
        28.0 * s
    }
}

/// Gap between two lines that share a spot.
fn stack_gap(corner_on: bool, s: f32) -> f32 {
    if corner_on { 4.0 * s } else { 10.0 * s }
}

/// One see-through ring from the speedometer rim outward. `thickness` is the same all the way around.
fn draw_ring(o: &Overlay, cx: f32, cy: f32, rim: f32, thickness: f32) {
    if thickness <= 0.5 {
        return;
    }
    o.circle(cx, cy, rim + thickness / 2.0, [0.0, 0.0, 0.0, 0.45], thickness);
}

/// Ring thickness: at least the largest line's background, and far enough to stay behind stacked lines.
fn ring_thickness(
    o: &Overlay,
    lines: &[Extra<'_>],
    corner_on: bool,
    wrap_on: bool,
    loose: bool,
    cx: f32,
    cy: f32,
    hw: f32,
    hh: f32,
    rim: f32,
    s: f32,
) -> f32 {
    let mut thick = 0.0f32;
    let mut used = [0.0f32; 9];
    let mut stacked = [false; 9];
    for line in lines {
        let size = line.size.clamp(10.0, 32.0);
        let sz = px(o, s, size);
        let (tw, th) = o.measure(line.text, sz);
        thick = thick.max(plate_size(th, s));
        let spot = line.spot.around_dial(corner_on);
        let slot = spot as usize;
        let ox = line.ox.clamp(OFFSET_MIN as f32, OFFSET_MAX as f32) * s;
        let oy = line.oy.clamp(OFFSET_MIN as f32, OFFSET_MAX as f32) * s;
        let again = stacked[slot];
        stacked[slot] = true;
        if wrap_on && spot != Spot::Center {
            let base = crate::wrap::radius(rim, s, used[slot], th, true, spot, loose);
            let radius = (base - oy).max(rim + used[slot] + 4.0 * s);
            let outer = crate::wrap::outer(radius, th, s, spot);
            // A second line on the same spot sits outside the first, so the ring grows to stay behind it.
            if again || oy < 0.0 {
                thick = thick.max(outer - rim);
            }
            used[slot] = outer - rim;
            continue;
        }
        let gap = bezel(th, s);
        let (x0, y0, align, dir) = spot_origin_gap(spot, cx, cy, hw, hh, gap);
        let x = x0 + ox;
        let y = if spot == Spot::Center {
            cy - th / 2.0 + used[slot] + oy
        } else if dir < 0.0 {
            y0 - th + used[slot] * dir + oy
        } else {
            y0 + used[slot] * dir + oy
        };
        if again || oy.abs() > 0.5 || ox.abs() > 0.5 {
            let (left, top, width, height) = panel_box(x, y, tw, th, align, s);
            let outward = match spot {
                Spot::Above | Spot::TopLeft | Spot::TopRight => cy - top,
                Spot::Below | Spot::BottomLeft | Spot::BottomRight => top + height - cy,
                Spot::Left => cx - left,
                Spot::Right => left + width - cx,
                Spot::Center => (cx - left).max(left + width - cx).max(cy - top).max(top + height - cy),
            };
            thick = thick.max(outward - rim);
        }
        used[slot] += th + stack_gap(corner_on, s);
    }
    thick
}

/// Car name, model, gear and cruise, each at the spot chosen in the settings.
/// Lines that share a spot stack away from the dial. `panel` draws a translucent plate behind each line.
/// With the plate on, that plate reaches the speedometer. `wrap` curves each line along its spot.
/// `ring` draws one uniform ring around the speedometer instead of a plate on each line.
pub fn extras(o: &Overlay, lines: &[Extra<'_>], corner_on: bool, panel_on: bool, wrap_on: bool, ring_on: bool) {
    let lines: Vec<Extra<'_>> = lines.iter().copied().filter(|line| !line.text.is_empty()).collect();
    // With the dial off the readouts are a plain vertical list. Wrap and the ring belong to the dial.
    if !corner_on {
        stack_off(o, &lines, panel_on);
        return;
    }
    let (cx, cy, hw, hh, s) = anchor(o, corner_on);
    let rim = crate::wrap::rim(hw, hh, s, corner_on);
    // With the dial off, wrapping around the small speed block would run through the dial's old circle.
    // Curve those lines around that circle instead, so the empty dial area stays clear.
    let wrap_dial = wrap_on && !corner_on;
    let (wcx, wcy, wrim) = if wrap_dial {
        let r = 120.0 * s;
        (o.width - 60.0 * s - r, o.height - 70.0 * s - r, r)
    } else {
        (cx, cy, rim)
    };
    let wrap_loose = !corner_on && !wrap_dial;
    let ring = panel_on && ring_on;
    if ring && !lines.is_empty() {
        let (rcx, rcy, rrim) = if wrap_dial { (wcx, wcy, wrim) } else { (cx, cy, rim) };
        let thick = ring_thickness(o, &lines, corner_on, wrap_on, wrap_loose, rcx, rcy, hw, hh, rrim, s);
        draw_ring(o, rcx, rcy, rrim, thick);
    }
    if lines.is_empty() {
        return;
    }
    let plated = panel_on && !ring;
    let mut used = [0.0f32; 9];
    for line in lines {
        let size = line.size.clamp(10.0, 32.0);
        let sz = px(o, s, size);
        let (tw, th) = o.measure(line.text, sz);
        let spot = line.spot.around_dial(corner_on);
        let slot = spot as usize;
        let ox = line.ox.clamp(OFFSET_MIN as f32, OFFSET_MAX as f32) * s;
        let oy = line.oy.clamp(OFFSET_MIN as f32, OFFSET_MAX as f32) * s;
        if wrap_on && spot != Spot::Center {
            let base = crate::wrap::radius(wrim, s, used[slot], th, panel_on, spot, wrap_loose);
            // Right slides clockwise, left counter-clockwise. Down moves toward the dial, up moves away.
            let radius = (base - oy).max(wrim + used[slot] + 4.0 * s);
            let turn = if radius > 1.0 { ox / radius } else { 0.0 };
            crate::wrap::draw(o, line.text, size * s, line.color, wcx, wcy, radius, spot, turn, plated, wrim + used[slot], s);
            used[slot] =
                if panel_on { crate::wrap::outer(radius, th, s, spot) - wrim } else { used[slot] + th + stack_gap(corner_on, s) };
            continue;
        }
        // On the ring, the line sits a bezel outside the rim so the ring stays behind the letters.
        let gap = line_gap(corner_on, ring, th, s);
        let (x0, y0, align, dir) = spot_origin_gap(spot, cx, cy, hw, hh, gap);
        let x = x0 + ox;
        // Text y is the top of the line. Spots that stack upward have to start a line-height above the anchor.
        // Centre sits in the middle of the bottom-right block.
        let y = if spot == Spot::Center {
            cy - th / 2.0 + used[slot] + oy
        } else if dir < 0.0 {
            y0 - th + used[slot] * dir + oy
        } else {
            y0 + used[slot] * dir + oy
        };
        if plated {
            // Only the line nearest the dial stretches its plate in to touch it.
            if used[slot] == 0.0 && spot != Spot::Center {
                panel_touching(o, x, y, tw, th, align, s, cx, cy, rim);
            } else {
                panel(o, x, y, tw, th, align, s);
            }
        }
        sky_text_at(o, x, y, line.text, sz, line.color, s, align);
        used[slot] += th + stack_gap(corner_on, s);
    }
}

/// Dial off: a centered column in the bottom-right. Spot 1 is the top line.
/// An empty spot keeps its place, so the lines below it stay put and leave a gap.
/// A transparent background is a plate behind each line, not a ring where the dial would be.
fn stack_off(o: &Overlay, lines: &[Extra<'_>], panel_on: bool) {
    if lines.is_empty() {
        return;
    }
    let s = o.height / 1080.0;
    let cx = o.width - 60.0 * s - 70.0 * s;
    let mut slots: [Vec<Extra<'_>>; 8] = Default::default();
    for line in lines {
        let slot = line.slot.min(SLOT_COUNT - 1) as usize;
        slots[slot].push(*line);
    }
    let Some(last) = slots.iter().rposition(|slot| !slot.is_empty()) else { return };
    let gap = stack_gap(false, s);
    let empty_h = 22.0 * s;
    let mut y_bottom = o.height - 70.0 * s;
    for slot in (0..=last).rev() {
        if slots[slot].is_empty() {
            y_bottom -= empty_h + gap;
            continue;
        }
        for line in slots[slot].iter().rev() {
            let size = line.size.clamp(10.0, 32.0);
            let sz = px(o, s, size);
            let (tw, th) = o.measure(line.text, sz);
            let ox = line.ox.clamp(OFFSET_MIN as f32, OFFSET_MAX as f32) * s;
            let oy = line.oy.clamp(OFFSET_MIN as f32, OFFSET_MAX as f32) * s;
            let y = y_bottom - th + oy;
            let x = cx + ox;
            if panel_on {
                panel(o, x, y, tw, th, 1, s);
            }
            sky_text_at(o, x, y, line.text, sz, line.color, s, 1);
            y_bottom = y - gap;
        }
    }
}

/// Speed in the bottom-right corner when the round dial is off.
#[cfg_attr(not(test), allow(dead_code))]
pub fn corner_speed(o: &Overlay, u: &Units, value: f32, panel_on: bool, ring_on: bool) {
    let text = format!("{} {}", whole(value), u.name);
    let c = if value.round() >= u.red { RED } else { WHITE };
    extras(
        o,
        &[Extra { text: &text, size: SPEED_SIZE, color: c, spot: Spot::Center, slot: 4, ox: 0.0, oy: 0.0 }],
        false,
        panel_on,
        false,
        ring_on,
    );
}

/// The bottom-right speed as a line, so it can share the same spots as the other readouts.
pub fn speed_line(u: &Units, value: f32) -> (String, [f32; 4]) {
    let text = format!("{} {}", whole(value), u.name);
    let c = if value.round() >= u.red { RED } else { WHITE };
    (text, c)
}

/// The round dial in the bottom-right corner.
pub fn corner(o: &Overlay, u: &Units, value: f32) {
    let s = o.height / 1080.0;
    let r = 120.0 * s;
    let (cx, cy) = (o.width - 60.0 * s - r, o.height - 70.0 * s - r);
    // 240 degrees, from lower left (210 deg) clockwise to lower right (-30 deg)
    let angle = |v: f32| (210.0 - 240.0 * (v / u.max).clamp(0.0, 1.0)) * PI / 180.0;
    let at = |a: f32, rad: f32| (cx + rad * a.cos(), cy - rad * a.sin());
    o.rect(cx - r, cy - r, 2.0 * r, 2.0 * r, [0.0, 0.0, 0.0, 0.55], r);
    o.circle(cx, cy, r - 2.0 * s, [1.0, 1.0, 1.0, 0.25], 2.0 * s);
    let major = u.dial_step;
    let mut v = 0.0;
    while v <= u.max + 0.01 {
        let a = angle(v);
        let is_major = (v / major).fract().abs() < 1e-3;
        let (len, th) = if is_major { (16.0 * s, 3.0 * s) } else { (8.0 * s, 1.5 * s) };
        let (x1, y1) = at(a, r - 8.0 * s);
        let (x2, y2) = at(a, r - 8.0 * s - len);
        let c = if v >= u.red { RED } else { WHITE };
        o.line(x1, y1, x2, y2, c, th);
        if is_major {
            let (tx, ty) = at(a, r - 44.0 * s);
            let sz = px(o, s, 15.0);
            let (_, th) = o.measure("0", sz);
            o.text(tx, ty - th / 2.0, &format!("{}", v as u32), sz, c, 1);
        }
        v += major / 4.0;
    }
    let a = angle(value);
    let (nx, ny) = at(a, r - 22.0 * s);
    let (bx, by) = at(a + PI, 14.0 * s);
    o.line(bx, by, nx, ny, NEEDLE, 4.0 * s);
    o.rect(cx - 9.0 * s, cy - 9.0 * s, 18.0 * s, 18.0 * s, [0.85, 0.85, 0.85, 1.0], 9.0 * s);
    o.text(cx, cy + 34.0 * s, &whole(value), px(o, s, 30.0), WHITE, 1);
    o.text(cx, cy + 74.0 * s, u.name, px(o, s, 12.0), GREY, 1);
}

fn whole(value: f32) -> String {
    format!("{}", value.round().max(0.0) as u32)
}

/// Where the compass speed starts: below the compass' letters and markers (they end 73 pixels down
/// at 1080p), or at the edge of the picture for those who play without the compass.
fn top(at_edge: bool) -> f32 {
    if at_edge { 24.0 } else { 86.0 }
}

/// The number's sizes to choose from: name and height on a 1080p screen.
pub const SIZES: [(&str, f32); 11] = [
    ("10", 10.0),
    ("12", 12.0),
    ("14", 14.0),
    ("16", 16.0),
    ("18", 18.0),
    ("20", 20.0),
    ("24", 24.0),
    ("28", 28.0),
    ("32", 32.0),
    ("40", 40.0),
    ("48", 48.0),
];
/// Size 12.
pub const DEFAULT_SIZE: u32 = 1;

pub fn size(index: u32) -> f32 {
    SIZES.get(index as usize).unwrap_or(&SIZES[DEFAULT_SIZE as usize]).1
}
/// The largest size that still has the unit on the same line: under a small number the unit would
/// look like the main thing.
const ONE_LINE: f32 = 20.0;

/// `size` is the height of the number's line in pixels at 1080p.
pub fn digital(o: &Overlay, u: &Units, value: f32, size: f32, at_edge: bool) {
    let s = o.height / 1080.0;
    let (cx, y) = (o.width / 2.0, top(at_edge) * s);
    let c = if value.round() >= u.red { RED } else { WHITE };
    if size <= ONE_LINE {
        sky_text(o, cx, y, &format!("{} {}", whole(value), u.name), px(o, s, size), c, s);
    } else {
        sky_text(o, cx, y, &whole(value), px(o, s, size), c, s);
        sky_text(o, cx, y + (size + 1.0) * s, u.name, px(o, s, 13.0), GREY, s);
    }
}

/// Half the wheel's width at 1080p.
const WHEEL: f32 = 118.0;
/// How far the wheel turns from one number to the next.
const STEP: f32 = 25.0 * PI / 180.0;

/// Where a mark sits on the wheel: sideways from the middle, and how much of it faces the viewer
/// (1 in the middle, 0 at the rim). `None` when it's round the back.
fn on_wheel(mark: f32, value: f32, step: f32) -> Option<(f32, f32)> {
    let a = (mark - value) / step * STEP;
    (a.abs() < PI / 2.0).then(|| (WHEEL * a.sin(), a.cos()))
}

/// A wheel lying on its side, turning along the compass: the speed is at the pointer in the middle.
pub fn wheel(o: &Overlay, u: &Units, value: f32, at_edge: bool) {
    let s = o.height / 1080.0;
    let (cx, y) = (o.width / 2.0, top(at_edge) * s);
    let (r, h) = (WHEEL * s, 38.0 * s);
    // the drum: dark in the middle, gone at the rims, like the compass' own ends
    let (mid, rim) = ([0.0, 0.0, 0.0, 0.5], [0.0, 0.0, 0.0, 0.0]);
    o.rect_gradient(cx - r, y, r, h, &[rim, mid, mid, rim]);
    o.rect_gradient(cx, y, r, h, &[mid, rim, rim, mid]);
    let (edge, none) = ([1.0, 1.0, 1.0, 0.55], [1.0, 1.0, 1.0, 0.0]);
    for ey in [y, y + h - 1.5 * s] {
        o.rect_gradient(cx - r, ey, r, 1.5 * s, &[none, edge, edge, none]);
        o.rect_gradient(cx, ey, r, 1.5 * s, &[edge, none, none, edge]);
    }
    let tick = u.wheel_step / 4.0;
    let reach = u.wheel_step * (PI / 2.0) / STEP;
    let first = ((value - reach) / tick).ceil().max(0.0) as u32;
    let last = ((value + reach) / tick).floor().max(0.0) as u32;
    for i in first..=last {
        let v = i as f32 * tick;
        let Some((x, face)) = on_wheel(v, value, u.wheel_step) else { continue };
        if face < 0.2 {
            continue; // too close together there
        }
        let x = cx + x * s;
        let c = alpha(if v >= u.red { RED } else { WHITE }, ((face - 0.2) / 0.5).min(1.0));
        let is_major = i % 4 == 0;
        let (len, th) = if is_major { (9.0, 2.5) } else { (5.0, 1.5) };
        o.line(x, y + 2.0 * s, x, y + (2.0 + len) * s, c, (th * s * face).max(1.0));
        if is_major && face > 0.35 {
            // smaller towards the rims, as the compass does with its letters
            let sz = px(o, s, 18.0 * (0.45 + 0.55 * face));
            let (_, th) = o.measure("0", sz);
            o.text(x, y + 23.5 * s - th / 2.0, &format!("{}", v as u32), sz, c, 1);
        }
    }
    // the pointer stands on the wheel's lower edge, clear of the ticks
    let py = y + h;
    o.triangle(cx - 6.0 * s, py + 7.0 * s, cx + 6.0 * s, py + 7.0 * s, cx, py - 3.0 * s, NEEDLE);
    sky_text(o, cx, py + 9.0 * s, u.name, px(o, s, 12.0), GREY, s);
}

#[cfg(test)]
mod tests {
    use super::*;
    use pengvin_mod::overlay::{MeshVertex, Utf8};
    use std::fmt::Write as _;

    #[test]
    fn the_dials_numbers_never_touch() {
        for u in [&MPH, &KMH] {
            let r = record(1920.0, 1080.0, |o| corner(o, u, 0.0));
            // (left, top, right, bottom) of the numbers around the dial; the speed and the unit come last
            let mut boxes: Vec<[f32; 4]> = r
                .lines()
                .filter(|l| l.starts_with("text"))
                .map(|l| {
                    let mut f = l.split('\t').skip(1);
                    let n: Vec<f32> = f.next().unwrap().split(' ').map(|x| x.parse().unwrap()).collect();
                    let (h, w) = (n[2] * 17.0, f.next().unwrap().len() as f32 * n[2] * 17.0 * 0.64);
                    [n[0] - w / 2.0, n[1], n[0] + w / 2.0, n[1] + h]
                })
                .collect();
            boxes.truncate(boxes.len() - 2);
            assert!(boxes.len() > 5);
            for (i, a) in boxes.iter().enumerate() {
                for b in &boxes[i + 1..] {
                    assert!(a[0] > b[2] + 4.0 || b[0] > a[2] + 4.0 || a[1] > b[3] || b[1] > a[3], "{}: {a:?} {b:?}", u.name);
                }
            }
        }
    }

    #[test]
    fn the_size_names_match_and_the_default_is_12() {
        assert!(SIZES.iter().all(|(name, px)| name.parse::<f32>() == Ok(*px)));
        assert_eq!((size(DEFAULT_SIZE), size(99)), (12.0, 12.0));
    }

    #[test]
    fn the_speed_is_at_the_pointer_and_the_wheel_ends_at_its_rims() {
        for (u, v) in [(&MPH, 0.0), (&MPH, 82.0), (&KMH, 132.0)] {
            assert_eq!(on_wheel(v, v, u.wheel_step), Some((0.0, 1.0)));
            let (l, r) = (on_wheel(v - 5.0, v, u.wheel_step).unwrap(), on_wheel(v + 5.0, v, u.wheel_step).unwrap());
            assert!(l.0 < 0.0 && r.0 > 0.0 && (l.0 + r.0).abs() < 1e-3);
            assert!(on_wheel(v + 4.0 * u.wheel_step, v, u.wheel_step).is_none());
        }
    }

    #[test]
    fn unknown_choices_are_off() {
        assert_eq!([0, 1, 2, 9].map(Compass::from_choice), [Compass::Off, Compass::Digital, Compass::Wheel, Compass::Off]);
    }

    #[test]
    fn extras_draw_the_lines_that_are_on_and_skip_the_ones_that_are_off() {
        let all = record(1920.0, 1080.0, |o| {
            extras(
                o,
                &[
                    Extra {
                        text: "Bravado Banshee",
                        size: NAME_SIZE,
                        color: NAME_COLOR,
                        spot: Spot::Above,
                        slot: 0,
                        ox: 0.0,
                        oy: 0.0,
                    },
                    Extra { text: "banshee", size: MODEL_SIZE, color: MODEL_COLOR, spot: Spot::Above, slot: 0, ox: 0.0, oy: 0.0 },
                    Extra { text: "Gear 3", size: GEAR_SIZE, color: GEAR_COLOR, spot: Spot::Above, slot: 0, ox: 0.0, oy: 0.0 },
                    Extra {
                        text: "Cruise 62 MPH",
                        size: CRUISE_SIZE,
                        color: CRUISE_COLOR,
                        spot: Spot::Above,
                        slot: 0,
                        ox: 0.0,
                        oy: 0.0,
                    },
                ],
                true,
                false,
                false,
                false,
            )
        });
        assert!(
            all.contains("Bravado Banshee") && all.contains("banshee") && all.contains("Gear 3") && all.contains("Cruise 62 MPH")
        );
        let none = record(1920.0, 1080.0, |o| extras(o, &[], true, false, false, false));
        assert!(!none.contains("text"));
        let gear_only = record(1920.0, 1080.0, |o| {
            extras(
                o,
                &[Extra { text: "Gear R", size: GEAR_SIZE, color: GEAR_COLOR, spot: Spot::Above, slot: 0, ox: 0.0, oy: 0.0 }],
                false,
                false,
                false,
                false,
            )
        });
        assert!(gear_only.contains("Gear R") && !gear_only.contains("banshee"));
        for l in all.lines().filter(|l| l.starts_with("text")) {
            let y: f32 = l.split('\t').nth(1).unwrap().split(' ').nth(1).unwrap().parse().unwrap();
            // above the dial, which starts at 1080 - 70 - 240, with the line itself clear of that edge
            assert!(y < 770.0 - 18.0, "{l}");
        }
    }

    #[test]
    fn assigned_spots_sit_around_the_dial_and_the_panel_can_be_drawn() {
        let around = record(1920.0, 1080.0, |o| {
            extras(
                o,
                &[
                    Extra {
                        text: "Bravado Banshee",
                        size: NAME_SIZE,
                        color: NAME_COLOR,
                        spot: Spot::TopLeft,
                        slot: 0,
                        ox: 0.0,
                        oy: 0.0,
                    },
                    Extra { text: "banshee", size: MODEL_SIZE, color: MODEL_COLOR, spot: Spot::Right, slot: 0, ox: 0.0, oy: 0.0 },
                    Extra {
                        text: "Cruise 62 MPH",
                        size: CRUISE_SIZE,
                        color: CRUISE_COLOR,
                        spot: Spot::Below,
                        slot: 0,
                        ox: 0.0,
                        oy: 0.0,
                    },
                ],
                true,
                true,
                false,
                false,
            )
        });
        let text_x = |label: &str| {
            around
                .lines()
                .find(|l| l.starts_with("text") && l.ends_with(label))
                .unwrap()
                .split('\t')
                .nth(1)
                .unwrap()
                .split(' ')
                .next()
                .unwrap()
                .parse::<f32>()
                .unwrap()
        };
        let dial_cx = 1920.0 - 60.0 - 120.0;
        assert!(text_x("Bravado Banshee") < dial_cx - 120.0);
        assert!(text_x("banshee") > dial_cx + 120.0);
        assert!(around.contains("rect"));
        let bare = record(1920.0, 1080.0, |o| {
            extras(
                o,
                &[Extra {
                    text: "Gear 3",
                    size: GEAR_SIZE,
                    color: GEAR_COLOR,
                    spot: Spot::BottomRight,
                    slot: 0,
                    ox: 0.0,
                    oy: 0.0,
                }],
                false,
                false,
                false,
                false,
            )
        });
        assert!(bare.contains("Gear 3") && !bare.contains("rect"));
        let speed = record(1920.0, 1080.0, |o| corner_speed(o, &MPH, 42.0, true, false));
        assert!(speed.contains("42 MPH") && speed.contains("rect"));
        assert_eq!(Spot::from_choice(2), Spot::TopLeft);
        assert_eq!(SPOTS[5], "Right");
    }

    #[test]
    fn wrapped_lines_curve_around_the_dial_and_keep_their_spots() {
        let wrapped = record(1920.0, 1080.0, |o| {
            extras(
                o,
                &[
                    Extra {
                        text: "Vapid Dominator",
                        size: NAME_SIZE,
                        color: NAME_COLOR,
                        spot: Spot::Above,
                        slot: 0,
                        ox: 0.0,
                        oy: 0.0,
                    },
                    Extra { text: "Gear 1", size: GEAR_SIZE, color: GEAR_COLOR, spot: Spot::Right, slot: 0, ox: 0.0, oy: 0.0 },
                ],
                true,
                false,
                true,
                false,
            )
        });
        assert!(wrapped.contains("V") && wrapped.contains("G"));
        let ys: Vec<f32> = wrapped
            .lines()
            .filter(|l| l.starts_with("text") && l.ends_with('V') || l.starts_with("text") && l.ends_with('r'))
            .map(|l| l.split('\t').nth(1).unwrap().split(' ').nth(1).unwrap().parse().unwrap())
            .collect();
        assert!(ys.len() >= 2, "{wrapped}");
        assert!((ys[0] - ys[ys.len() - 1]).abs() > 4.0, "{wrapped}");
        let right: Vec<f32> = wrapped
            .lines()
            .filter(|l| l.starts_with("text") && (l.ends_with('G') || l.ends_with('1')))
            .map(|l| l.split('\t').nth(1).unwrap().split(' ').next().unwrap().parse().unwrap())
            .collect();
        let dial_cx = 1920.0 - 60.0 - 120.0;
        assert!(right.iter().all(|x| *x > dial_cx), "{wrapped}");
        let bigger = record(1920.0, 1080.0, |o| {
            extras(
                o,
                &[Extra { text: "Gear 1", size: 32.0, color: GEAR_COLOR, spot: Spot::Above, slot: 0, ox: 0.0, oy: 0.0 }],
                true,
                false,
                false,
                false,
            )
        });
        let scale: f32 = bigger
            .lines()
            .find(|l| l.starts_with("text") && l.ends_with("Gear 1"))
            .unwrap()
            .split('\t')
            .nth(1)
            .unwrap()
            .split(' ')
            .nth(2)
            .unwrap()
            .parse()
            .unwrap();
        let normal = record(1920.0, 1080.0, |o| {
            extras(
                o,
                &[Extra { text: "Gear 1", size: GEAR_SIZE, color: GEAR_COLOR, spot: Spot::Above, slot: 0, ox: 0.0, oy: 0.0 }],
                true,
                false,
                false,
                false,
            )
        });
        let base: f32 = normal
            .lines()
            .find(|l| l.starts_with("text") && l.ends_with("Gear 1"))
            .unwrap()
            .split('\t')
            .nth(1)
            .unwrap()
            .split(' ')
            .nth(2)
            .unwrap()
            .parse()
            .unwrap();
        assert!(scale > base * 1.5, "{scale} {base}");
        let plated = record(1920.0, 1080.0, |o| {
            extras(
                o,
                &[Extra { text: "Gear 1", size: GEAR_SIZE, color: GEAR_COLOR, spot: Spot::Above, slot: 0, ox: 0.0, oy: 0.0 }],
                true,
                true,
                false,
                false,
            )
        });
        let rect = plated.lines().find(|l| l.starts_with("rect")).unwrap();
        let nums: Vec<f32> = rect.split('\t').nth(1).unwrap().split(' ').map(|n| n.parse().unwrap()).collect();
        let dial_top = 1080.0 - 70.0 - 240.0;
        assert!(nums[1] + nums[3] >= dial_top - 1.0, "{rect}");
    }

    #[test]
    fn offsets_move_straight_and_wrapped_lines() {
        let text_xy = |drawn: &str, label: &str| {
            let line = drawn.lines().find(|l| l.starts_with("text") && l.ends_with(label)).unwrap();
            let nums: Vec<f32> = line.split('\t').nth(1).unwrap().split(' ').take(2).map(|n| n.parse().unwrap()).collect();
            (nums[0], nums[1])
        };
        let plain = record(1920.0, 1080.0, |o| {
            extras(
                o,
                &[Extra { text: "Gear 1", size: GEAR_SIZE, color: GEAR_COLOR, spot: Spot::Above, slot: 0, ox: 0.0, oy: 0.0 }],
                true,
                false,
                false,
                false,
            )
        });
        let moved = record(1920.0, 1080.0, |o| {
            extras(
                o,
                &[Extra { text: "Gear 1", size: GEAR_SIZE, color: GEAR_COLOR, spot: Spot::Above, slot: 0, ox: 40.0, oy: -25.0 }],
                true,
                false,
                false,
                false,
            )
        });
        let (x0, y0) = text_xy(&plain, "Gear 1");
        let (x1, y1) = text_xy(&moved, "Gear 1");
        assert!((x1 - x0 - 40.0).abs() < 0.1, "{x0} {x1}");
        assert!((y1 - y0 + 25.0).abs() < 0.1, "{y0} {y1}");

        let cx = 1920.0 - 60.0 - 120.0;
        let cy = 1080.0 - 70.0 - 120.0;
        let polar = |drawn: &str| {
            let (x, y) = text_xy(drawn, "G");
            let dx = x - cx;
            let dy = y - cy;
            (dy.atan2(dx), (dx * dx + dy * dy).sqrt())
        };
        let wrapped = record(1920.0, 1080.0, |o| {
            extras(
                o,
                &[Extra { text: "Gear 1", size: GEAR_SIZE, color: GEAR_COLOR, spot: Spot::Right, slot: 0, ox: 0.0, oy: 0.0 }],
                true,
                false,
                true,
                false,
            )
        });
        let clockwise = record(1920.0, 1080.0, |o| {
            extras(
                o,
                &[Extra { text: "Gear 1", size: GEAR_SIZE, color: GEAR_COLOR, spot: Spot::Right, slot: 0, ox: 30.0, oy: 0.0 }],
                true,
                false,
                true,
                false,
            )
        });
        let inward = record(1920.0, 1080.0, |o| {
            extras(
                o,
                &[Extra { text: "Gear 1", size: GEAR_SIZE, color: GEAR_COLOR, spot: Spot::Right, slot: 0, ox: 0.0, oy: 18.0 }],
                true,
                false,
                true,
                false,
            )
        });
        let (a0, r0) = polar(&wrapped);
        let (a1, _) = polar(&clockwise);
        let (a2, r2) = polar(&inward);
        assert!(a1 > a0 + 0.05, "{a0} {a1}");
        // The recorded point is the glyph origin, a little off the arc, so the inward step is smaller than 18.
        assert!(r2 < r0 - 2.0, "{r0} {r2}");
        assert!((a2 - a0).abs() < 0.08, "{a0} {a2}");
    }

    #[test]
    fn the_plate_scales_with_the_text_and_leaves_a_bezel() {
        let plate = |size: f32| {
            let drawn = record(1920.0, 1080.0, |o| {
                extras(
                    o,
                    &[Extra { text: "Gear 1", size, color: GEAR_COLOR, spot: Spot::Above, slot: 0, ox: 0.0, oy: 0.0 }],
                    true,
                    true,
                    false,
                    false,
                )
            });
            let rect = drawn.lines().find(|l| l.starts_with("rect")).unwrap();
            let nums: Vec<f32> = rect.split('\t').nth(1).unwrap().split(' ').map(|n| n.parse().unwrap()).collect();
            let text = drawn.lines().find(|l| l.starts_with("text") && l.ends_with("Gear 1")).unwrap();
            let scale: f32 = text.split('\t').nth(1).unwrap().split(' ').nth(2).unwrap().parse().unwrap();
            (nums[2], nums[3], scale)
        };
        let (w_small, h_small, s_small) = plate(GEAR_SIZE);
        let (w_big, h_big, s_big) = plate(32.0);
        let text_w = |scale: f32| "Gear 1".len() as f32 * 9.0 * scale;
        let text_h = |scale: f32| 17.0 * scale;
        assert!(w_small > text_w(s_small) + 4.0, "{w_small}");
        assert!(h_small > text_h(s_small) + 4.0, "{h_small}");
        assert!(h_big > h_small + 8.0, "{h_small} {h_big}");
        assert!(w_big > w_small, "{w_small} {w_big}");
        assert!(s_big > s_small);
    }

    #[test]
    fn the_ring_is_one_band_as_thick_as_the_largest_plate() {
        let drawn = record(1920.0, 1080.0, |o| {
            extras(
                o,
                &[
                    Extra { text: "banshee", size: MODEL_SIZE, color: MODEL_COLOR, spot: Spot::Above, slot: 0, ox: 0.0, oy: 0.0 },
                    Extra { text: "Gear 1", size: GEAR_SIZE, color: GEAR_COLOR, spot: Spot::Right, slot: 0, ox: 0.0, oy: 0.0 },
                ],
                true,
                true,
                false,
                true,
            )
        });
        assert!(drawn.contains("circle"), "{drawn}");
        assert!(!drawn.contains("rect"), "{drawn}");
        let circle = drawn.lines().find(|l| l.starts_with("circle")).unwrap();
        let nums: Vec<f32> = circle.split('\t').nth(1).unwrap().split(' ').map(|n| n.parse().unwrap()).collect();
        let thick = nums[7];
        let gear_plate = plate_size(GEAR_SIZE, 1.0);
        assert!((thick - gear_plate).abs() < 0.2, "{thick} {gear_plate}");
        let stacked = record(1920.0, 1080.0, |o| {
            extras(
                o,
                &[
                    Extra {
                        text: "Vapid Dominator",
                        size: NAME_SIZE,
                        color: NAME_COLOR,
                        spot: Spot::Above,
                        slot: 0,
                        ox: 0.0,
                        oy: 0.0,
                    },
                    Extra { text: "Gear 1", size: GEAR_SIZE, color: GEAR_COLOR, spot: Spot::Above, slot: 0, ox: 0.0, oy: 0.0 },
                ],
                true,
                true,
                true,
                true,
            )
        });
        let stacked_thick: f32 = stacked
            .lines()
            .find(|l| l.starts_with("circle"))
            .unwrap()
            .split('\t')
            .nth(1)
            .unwrap()
            .split(' ')
            .nth(7)
            .unwrap()
            .parse()
            .unwrap();
        assert!(stacked_thick > gear_plate + 8.0, "{stacked_thick} {gear_plate}");
        let rim = 120.0;
        assert!((nums[2] - (rim + thick / 2.0)).abs() < 0.2, "{circle}");
        let bare = record(1920.0, 1080.0, |o| {
            extras(
                o,
                &[Extra { text: "Gear 1", size: GEAR_SIZE, color: GEAR_COLOR, spot: Spot::Above, slot: 0, ox: 0.0, oy: 0.0 }],
                true,
                false,
                false,
                true,
            )
        });
        assert!(!bare.contains("circle"), "{bare}");
    }

    #[test]
    fn dial_off_lines_sit_farther_apart_and_the_speed_can_move_or_hide() {
        let text_y = |drawn: &str, label: &str| {
            drawn
                .lines()
                .find(|l| l.starts_with("text") && l.ends_with(label))
                .unwrap()
                .split('\t')
                .nth(1)
                .unwrap()
                .split(' ')
                .nth(1)
                .unwrap()
                .parse::<f32>()
                .unwrap()
        };
        let dial_on = record(1920.0, 1080.0, |o| {
            extras(
                o,
                &[Extra { text: "Gear 1", size: GEAR_SIZE, color: GEAR_COLOR, spot: Spot::Above, slot: 0, ox: 0.0, oy: 0.0 }],
                true,
                false,
                false,
                false,
            )
        });
        let dial_off = record(1920.0, 1080.0, |o| {
            extras(
                o,
                &[
                    Extra { text: "Gear 1", size: GEAR_SIZE, color: GEAR_COLOR, spot: Spot::Above, slot: 0, ox: 0.0, oy: 0.0 },
                    Extra { text: "42 MPH", size: SPEED_SIZE, color: NAME_COLOR, spot: Spot::Center, slot: 1, ox: 0.0, oy: 0.0 },
                ],
                false,
                true,
                true,
                true,
            )
        });
        let dial_top = 1080.0 - 70.0 - 240.0;
        assert!(text_y(&dial_on, "Gear 1") < dial_top - 18.0);
        assert!(text_y(&dial_off, "Gear 1") < text_y(&dial_off, "42 MPH"), "{dial_off}");
        assert!(dial_off.contains("42 MPH"));
        assert!(dial_off.contains("rect") && !dial_off.contains("circle"), "{dial_off}");
        let hidden = record(1920.0, 1080.0, |o| {
            extras(
                o,
                &[Extra { text: "Gear 1", size: GEAR_SIZE, color: GEAR_COLOR, spot: Spot::Above, slot: 0, ox: 0.0, oy: 0.0 }],
                false,
                false,
                false,
                false,
            )
        });
        assert!(hidden.contains("Gear 1") && !hidden.contains("42 MPH"));
    }

    #[test]
    fn dial_off_ignores_wrap_and_keeps_a_vertical_list() {
        let drawn = record(1920.0, 1080.0, |o| {
            extras(
                o,
                &[
                    Extra {
                        text: "Bravado Banshee",
                        size: NAME_SIZE,
                        color: NAME_COLOR,
                        spot: Spot::Left,
                        slot: 0,
                        ox: 0.0,
                        oy: 0.0,
                    },
                    Extra { text: "Gear 1", size: GEAR_SIZE, color: GEAR_COLOR, spot: Spot::Above, slot: 2, ox: 0.0, oy: 0.0 },
                    Extra { text: "42 MPH", size: SPEED_SIZE, color: NAME_COLOR, spot: Spot::Center, slot: 3, ox: 0.0, oy: 0.0 },
                ],
                false,
                false,
                true,
                true,
            )
        });
        assert!(
            drawn.contains("text\t") && drawn.contains("Bravado Banshee") && drawn.contains("Gear 1") && drawn.contains("42 MPH"),
            "{drawn}"
        );
        assert!(!drawn.contains("circle"), "{drawn}");
        let text_y = |label: &str| {
            drawn
                .lines()
                .find(|l| l.starts_with("text") && l.ends_with(label))
                .unwrap()
                .split('\t')
                .nth(1)
                .unwrap()
                .split(' ')
                .nth(1)
                .unwrap()
                .parse::<f32>()
                .unwrap()
        };
        assert!(text_y("Bravado Banshee") < text_y("Gear 1") && text_y("Gear 1") < text_y("42 MPH"), "{drawn}");
        assert_eq!(Spot::from_choice(SPEED_SPOT), Spot::Center);
        assert_eq!(SPOTS[8], "Center");
        let text_x = |label: &str| {
            drawn
                .lines()
                .find(|l| l.starts_with("text") && l.ends_with(label))
                .unwrap()
                .split('\t')
                .nth(1)
                .unwrap()
                .split(' ')
                .next()
                .unwrap()
                .parse::<f32>()
                .unwrap()
        };
        let align = |label: &str| {
            drawn
                .lines()
                .find(|l| l.starts_with("text") && l.ends_with(label))
                .unwrap()
                .split('\t')
                .nth(1)
                .unwrap()
                .split(' ')
                .nth(7)
                .unwrap()
                .parse::<f32>()
                .unwrap()
        };
        assert_eq!(align("Bravado Banshee"), 1.0, "{drawn}");
        assert_eq!(align("Gear 1"), 1.0, "{drawn}");
        assert!((text_x("Bravado Banshee") - text_x("Gear 1")).abs() < 0.1, "{drawn}");
        let packed = record(1920.0, 1080.0, |o| {
            extras(
                o,
                &[
                    Extra {
                        text: "Bravado Banshee",
                        size: NAME_SIZE,
                        color: NAME_COLOR,
                        spot: Spot::Left,
                        slot: 0,
                        ox: 0.0,
                        oy: 0.0,
                    },
                    Extra { text: "Gear 1", size: GEAR_SIZE, color: GEAR_COLOR, spot: Spot::Above, slot: 1, ox: 0.0, oy: 0.0 },
                ],
                false,
                false,
                false,
                false,
            )
        });
        let packed_y = |label: &str| {
            packed
                .lines()
                .find(|l| l.starts_with("text") && l.ends_with(label))
                .unwrap()
                .split('\t')
                .nth(1)
                .unwrap()
                .split(' ')
                .nth(1)
                .unwrap()
                .parse::<f32>()
                .unwrap()
        };
        assert!(
            text_y("Gear 1") - text_y("Bravado Banshee") > packed_y("Gear 1") - packed_y("Bravado Banshee") + 8.0,
            "{drawn}\n{packed}"
        );
    }

    // An overlay that writes down what it's told to draw.
    fn put(ctx: usize, name: &str, v: &[f32], t: &str) {
        // SAFETY: `ctx` is the String owned by `record` for the whole call.
        let out = unsafe { &mut *(ctx as *mut String) };
        assert!(v.iter().all(|x| x.is_finite()), "{name} {v:?}");
        let _ = writeln!(out, "{name}\t{}\t{t}", v.iter().map(|x| format!("{x:.3}")).collect::<Vec<_>>().join(" "));
    }
    unsafe extern "C" fn rect(c: usize, x: f32, y: f32, w: f32, h: f32, r: f32, g: f32, b: f32, a: f32, q: f32) {
        put(c, "rect", &[x, y, w, h, r, g, b, a, q], "")
    }
    unsafe extern "C" fn line(c: usize, x: f32, y: f32, w: f32, h: f32, r: f32, g: f32, b: f32, a: f32, q: f32) {
        put(c, "line", &[x, y, w, h, r, g, b, a, q], "")
    }
    unsafe extern "C" fn outline(_: usize, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {}
    unsafe extern "C" fn text(c: usize, x: f32, y: f32, t: Utf8, s: f32, r: f32, g: f32, b: f32, a: f32, al: i32) {
        // SAFETY: the view is alive during the call.
        let t = unsafe { std::str::from_utf8(std::slice::from_raw_parts(t.data, t.len)).unwrap() };
        put(c, "text", &[x, y, s, r, g, b, a, al as f32], t)
    }
    unsafe extern "C" fn measure(_: usize, t: Utf8, s: f32, w: *mut f32, h: *mut f32) {
        unsafe {
            *w = t.len as f32 * 9.0 * s;
            *h = 17.0 * s
        }
    }
    unsafe extern "C" fn image(_: usize, _: Utf8, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) -> i32 {
        0
    }
    unsafe extern "C" fn clip(_: usize, _: f32, _: f32, _: f32, _: f32) {}
    unsafe extern "C" fn pop(_: usize) {}
    unsafe extern "C" fn ccreate(_: usize, _: u32, _: u32) -> u32 {
        0
    }
    unsafe extern "C" fn cupdate(_: usize, _: u32, _: *const u8, _: usize, _: u32) -> i32 {
        0
    }
    unsafe extern "C" fn cdraw(_: usize, _: u32, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) -> i32 {
        0
    }
    unsafe extern "C" fn cdestroy(_: usize, _: u32) {}
    unsafe extern "C" fn release(_: usize, _: Utf8) -> i32 {
        0
    }
    unsafe extern "C" fn load(_: usize, _: u64, _: *const u8, _: usize, _: *mut u32, _: *mut u32) -> i32 {
        0
    }
    unsafe extern "C" fn drawmem(
        _: usize,
        _: u64,
        _: f32,
        _: f32,
        _: f32,
        _: f32,
        _: f32,
        _: f32,
        _: f32,
        _: f32,
        _: i32,
    ) -> i32 {
        0
    }
    unsafe extern "C" fn relmem(_: usize, _: u64) -> i32 {
        0
    }
    unsafe extern "C" fn cur(_: usize, _: u32, _: u32, _: u32, _: u32, _: u32, _: *const u8, _: usize, _: u32) -> i32 {
        0
    }
    unsafe extern "C" fn circle(c: usize, x: f32, y: f32, rad: f32, r: f32, g: f32, b: f32, a: f32, th: f32) {
        put(c, "circle", &[x, y, rad, r, g, b, a, th], "")
    }
    unsafe extern "C" fn triangle(c: usize, a: f32, b: f32, d: f32, e: f32, f: f32, g: f32, h: f32, i: f32, j: f32, k: f32) {
        put(c, "tri", &[a, b, d, e, f, g, h, i, j, k], "")
    }
    unsafe extern "C" fn grad(c: usize, x: f32, y: f32, w: f32, h: f32, k: *const [f32; 4]) {
        let k = unsafe { std::slice::from_raw_parts(k, 4) };
        let mut v = vec![x, y, w, h];
        k.iter().for_each(|q| v.extend(q));
        put(c, "grad", &v, "")
    }
    unsafe extern "C" fn mesh(_: usize, _: u32, _: *const MeshVertex, _: usize, _: *const u32, _: usize) {}

    fn record(w: f32, h: f32, f: impl FnOnce(&Overlay)) -> String {
        let mut out = String::new();
        let o = Overlay {
            size: size_of::<Overlay>() as u32,
            ctx: &raw mut out as usize,
            width: w,
            height: h,
            rect,
            outline,
            line,
            text,
            measure,
            image,
            push_clip: clip,
            pop_clip: pop,
            canvas_create: ccreate,
            canvas_update: cupdate,
            canvas_draw: cdraw,
            canvas_destroy: cdestroy,
            image_add: image,
            image_release: release,
            image_load_memory: load,
            image_draw_memory: drawmem,
            image_release_memory: relmem,
            canvas_update_rect: cur,
            canvas_draw_add: cdraw,
            circle,
            triangle,
            rect_gradient: grad,
            draw_mesh: mesh,
        };
        f(&o);
        out
    }

    #[test]
    fn everything_draws_at_any_speed_and_stays_near_the_compass() {
        let dir = std::env::var("SPEEDO_PREVIEW").ok();
        for (name, u) in [("mph", &MPH), ("kmh", &KMH)] {
            for v in [0.0, 3.4, 82.0, 137.0, 158.0, 431.0] {
                for edge in [false, true] {
                    let (d, w) = (
                        record(1920.0, 1080.0, |o| digital(o, u, v, size(DEFAULT_SIZE), edge)),
                        record(1920.0, 1080.0, |o| wheel(o, u, v, edge)),
                    );
                    assert!(d.contains(&whole(v)) && w.contains(u.name));
                    for l in w.lines().filter(|l| l.starts_with("text")) {
                        let x: f32 = l.split('\t').nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
                        assert!((x - 960.0).abs() <= WHEEL + 1.0);
                    }
                    if let Some(dir) = &dir {
                        let big = record(1920.0, 1080.0, |o| digital(o, u, v, 36.0, edge));
                        std::fs::write(format!("{dir}/digital36-{name}-{v}.txt"), big).unwrap();
                        let e = if edge { "-edge" } else { "" };
                        std::fs::write(format!("{dir}/digital-{name}-{v}{e}.txt"), d).unwrap();
                        std::fs::write(format!("{dir}/wheel-{name}-{v}{e}.txt"), w).unwrap();
                    }
                }
            }
        }
    }
}
