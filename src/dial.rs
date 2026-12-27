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

/// Car name, model and gear, stacked above the corner dial (or in that corner if the dial is off).
/// Empty strings are left out. Drawn from the bottom up so the gear sits nearest the dial.
pub fn extras(o: &Overlay, name: &str, model: &str, gear: &str, corner_on: bool) {
    let lines: Vec<(&str, f32, [f32; 4])> = [
        (!gear.is_empty()).then_some((gear, 18.0, WHITE)),
        (!model.is_empty()).then_some((model, 13.0, GREY)),
        (!name.is_empty()).then_some((name, 16.0, WHITE)),
    ]
    .into_iter()
    .flatten()
    .collect();
    if lines.is_empty() {
        return;
    }
    let s = o.height / 1080.0;
    let r = 120.0 * s;
    let right = o.width - 60.0 * s;
    let mut y = if corner_on { o.height - 70.0 * s - 2.0 * r - 10.0 * s } else { o.height - 70.0 * s };
    for (text, h, c) in lines {
        let sz = px(o, s, h);
        let (_, th) = o.measure(text, sz);
        y -= th;
        sky_text_at(o, right, y, text, sz, c, s, 2);
        y -= 4.0 * s;
    }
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
    ("10", 10.0), ("12", 12.0), ("14", 14.0), ("16", 16.0), ("18", 18.0), ("20", 20.0),
    ("24", 24.0), ("28", 28.0), ("32", 32.0), ("40", 40.0), ("48", 48.0),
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
            let mut boxes: Vec<[f32; 4]> = r.lines().filter(|l| l.starts_with("text")).map(|l| {
                let mut f = l.split('\t').skip(1);
                let n: Vec<f32> = f.next().unwrap().split(' ').map(|x| x.parse().unwrap()).collect();
                let (h, w) = (n[2] * 17.0, f.next().unwrap().len() as f32 * n[2] * 17.0 * 0.64);
                [n[0] - w / 2.0, n[1], n[0] + w / 2.0, n[1] + h]
            }).collect();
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
        let all = record(1920.0, 1080.0, |o| extras(o, "Bravado Banshee", "banshee", "Gear 3", true));
        assert!(all.contains("Bravado Banshee") && all.contains("banshee") && all.contains("Gear 3"));
        let none = record(1920.0, 1080.0, |o| extras(o, "", "", "", true));
        assert!(!none.contains("text"));
        let gear_only = record(1920.0, 1080.0, |o| extras(o, "", "", "Gear R", false));
        assert!(gear_only.contains("Gear R") && !gear_only.contains("banshee"));
        for l in all.lines().filter(|l| l.starts_with("text")) {
            let y: f32 = l.split('\t').nth(1).unwrap().split(' ').nth(1).unwrap().parse().unwrap();
            // above the dial, which starts at 1080 - 70 - 240
            assert!(y < 770.0, "{l}");
        }
    }

    // An overlay that writes down what it's told to draw.
    fn put(ctx: usize, name: &str, v: &[f32], t: &str) {
        // SAFETY: `ctx` is the String owned by `record` for the whole call.
        let out = unsafe { &mut *(ctx as *mut String) };
        assert!(v.iter().all(|x| x.is_finite()), "{name} {v:?}");
        let _ = writeln!(out, "{name}\t{}\t{t}", v.iter().map(|x| format!("{x:.3}")).collect::<Vec<_>>().join(" "));
    }
    unsafe extern "C" fn rect(c: usize, x: f32, y: f32, w: f32, h: f32, r: f32, g: f32, b: f32, a: f32, q: f32) { put(c, "rect", &[x, y, w, h, r, g, b, a, q], "") }
    unsafe extern "C" fn line(c: usize, x: f32, y: f32, w: f32, h: f32, r: f32, g: f32, b: f32, a: f32, q: f32) { put(c, "line", &[x, y, w, h, r, g, b, a, q], "") }
    unsafe extern "C" fn outline(_: usize, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {}
    unsafe extern "C" fn text(c: usize, x: f32, y: f32, t: Utf8, s: f32, r: f32, g: f32, b: f32, a: f32, al: i32) {
        // SAFETY: the view is alive during the call.
        let t = unsafe { std::str::from_utf8(std::slice::from_raw_parts(t.data, t.len)).unwrap() };
        put(c, "text", &[x, y, s, r, g, b, a, al as f32], t)
    }
    unsafe extern "C" fn measure(_: usize, t: Utf8, s: f32, w: *mut f32, h: *mut f32) { unsafe { *w = t.len as f32 * 9.0 * s; *h = 17.0 * s } }
    unsafe extern "C" fn image(_: usize, _: Utf8, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) -> i32 { 0 }
    unsafe extern "C" fn clip(_: usize, _: f32, _: f32, _: f32, _: f32) {}
    unsafe extern "C" fn pop(_: usize) {}
    unsafe extern "C" fn ccreate(_: usize, _: u32, _: u32) -> u32 { 0 }
    unsafe extern "C" fn cupdate(_: usize, _: u32, _: *const u8, _: usize, _: u32) -> i32 { 0 }
    unsafe extern "C" fn cdraw(_: usize, _: u32, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) -> i32 { 0 }
    unsafe extern "C" fn cdestroy(_: usize, _: u32) {}
    unsafe extern "C" fn release(_: usize, _: Utf8) -> i32 { 0 }
    unsafe extern "C" fn load(_: usize, _: u64, _: *const u8, _: usize, _: *mut u32, _: *mut u32) -> i32 { 0 }
    unsafe extern "C" fn drawmem(_: usize, _: u64, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32, _: i32) -> i32 { 0 }
    unsafe extern "C" fn relmem(_: usize, _: u64) -> i32 { 0 }
    unsafe extern "C" fn cur(_: usize, _: u32, _: u32, _: u32, _: u32, _: u32, _: *const u8, _: usize, _: u32) -> i32 { 0 }
    unsafe extern "C" fn circle(c: usize, x: f32, y: f32, rad: f32, r: f32, g: f32, b: f32, a: f32, th: f32) { put(c, "circle", &[x, y, rad, r, g, b, a, th], "") }
    unsafe extern "C" fn triangle(c: usize, a: f32, b: f32, d: f32, e: f32, f: f32, g: f32, h: f32, i: f32, j: f32, k: f32) { put(c, "tri", &[a, b, d, e, f, g, h, i, j, k], "") }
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
            size: size_of::<Overlay>() as u32, ctx: &raw mut out as usize, width: w, height: h, rect, outline, line, text, measure, image,
            push_clip: clip, pop_clip: pop, canvas_create: ccreate, canvas_update: cupdate, canvas_draw: cdraw, canvas_destroy: cdestroy,
            image_add: image, image_release: release, image_load_memory: load, image_draw_memory: drawmem, image_release_memory: relmem,
            canvas_update_rect: cur, canvas_draw_add: cdraw, circle, triangle, rect_gradient: grad, draw_mesh: mesh,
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
                    let (d, w) = (record(1920.0, 1080.0, |o| digital(o, u, v, size(DEFAULT_SIZE), edge)), record(1920.0, 1080.0, |o| wheel(o, u, v, edge)));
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
