//! Speedometer for PengVIn: an analog dial in the bottom-right corner while you drive.
//!
//! The script tick asks the game (natives) whether the player is in a vehicle and how fast it goes;
//! the overlay draws the dial. Hidden in the first-person car view (the dashboard has its own),
//! while the pause menu or phone is open, on loading and faded screens, and during cutscenes and
//! character switches where the game reports them.
//! Settings (Pause > PengVIn > Mods > Speedometer): on/off, mph or km/h; hotkey "Toggle
//! speedometer" (default F6, rebindable there).

use std::f32::consts::PI;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use pengvin_mod::actions::{ActionId, KeyChord};
use pengvin_mod::config::ConfigId;
use pengvin_mod::input as inp;
use pengvin_mod::overlay::Overlay;
use pengvin_mod::{Host, LogLevel, NativeMod, declare_mod};

// 64-bit native hashes for title 1.0.2.1 (same as PengVIn's cheat menu / VISE catalog).
const PLAYER_PED_ID: u64 = 0x6471_F11F_F69D_8A77;
const IS_PED_IN_ANY_VEHICLE: u64 = 0xE2DA_35F4_6685_4298;
const GET_VEHICLE_PED_IS_USING: u64 = 0xE5D1_5782_9F6B_52FE;
const GET_ENTITY_SPEED: u64 = 0x5ACC_207E_0494_5AEF;
const FIRST_PERSON_CAR_CAM: u64 = 0x7A1B_32DF_74B5_2D9A; // IS_CINEMATIC_FIRST_PERSON_VEHICLE_INTERIOR_CAM_RENDERING
const IS_SCREEN_FADED_OUT: u64 = 0x20D0_07B8_0AB8_D37F;
// resolved by name at start (hash unknown to us; skipped if the catalog doesn't know them)
const BY_NAME: [&str; 2] = ["IS_CUTSCENE_PLAYING", "IS_PLAYER_SWITCH_IN_PROGRESS"];

// Pause byte in the title image (game build 1.0.2.1; the same one PengVIn's Villain Wear reads).
/// The title's pause state: 0 running, 1 pause menu or phone, 2 loading/menu transition.
const GAME_PAUSED: usize = 0x0744_6278;

const MPH_PER_MS: f32 = 2.236_936;
const KMH_PER_MS: f32 = 3.6;

#[derive(Default)]
struct Shown {
    visible: bool,
    at: Option<Instant>, // last script tick; the title stops ticking while paused
    speed_ms: f32,
    needle: f32, // smoothed, in display units
}

struct Speedo {
    host: Host,
    on: AtomicBool,
    kmh: AtomicBool,
    by_name: [AtomicU32; 2], // low/high halves don't matter: store as index into `hashes`
    hashes: Mutex<[u64; 2]>,
    shown: Mutex<Shown>,
    last_reason: AtomicU32,
    demo: Mutex<Option<f32>>, // `<data dir>/demo` = a speed in mph to show (screenshots/tests)
}

impl Speedo {
    fn call1(&self, hash: u64, args: &[u64]) -> Option<u64> {
        // SAFETY: called from `tick`, i.e. on the title's script thread; args are plain values.
        unsafe { self.host.natives().call::<1>(hash, args) }.map(|r| r[0])
    }
    fn call2(&self, hash: u64, args: &[u64]) -> Option<[u64; 2]> {
        // SAFETY: as in `call1`.
        unsafe { self.host.natives().call::<2>(hash, args) }
    }
    fn flag(&self, hash: u64, args: &[u64]) -> bool {
        hash != 0 && self.call1(hash, args).is_some_and(|r| r & 0xff != 0)
    }

    fn paused(&self) -> bool {
        let base = self.host.title_base();
        if base == 0 {
            return false;
        }
        let mem = self.host.memory();
        let mut b = [0u8; 1];
        mem.read(base + GAME_PAUSED, &mut b) && b[0] != 0
    }

    /// What the dial should show this frame: `Ok(speed m/s)` or `Err(reason it's hidden)`.
    fn sample(&self) -> Result<f32, u32> {
        if !self.on.load(Ordering::Relaxed) {
            return Err(1);
        }
        if self.paused() {
            return Err(2);
        }
        let ped = self.call2(PLAYER_PED_ID, &[]).ok_or(3u32)?;
        if !self.flag(IS_PED_IN_ANY_VEHICLE, &[ped[0], ped[1], 0, 0, 0]) {
            return Err(4);
        }
        let veh = self.call2(GET_VEHICLE_PED_IS_USING, &[ped[0], ped[1], 0]).ok_or(5u32)?;
        if veh == [0, 0] {
            return Err(5);
        }
        if self.flag(FIRST_PERSON_CAR_CAM, &[]) {
            return Err(6);
        }
        if self.flag(IS_SCREEN_FADED_OUT, &[]) {
            return Err(7);
        }
        let named = *self.hashes.lock().unwrap();
        if named.iter().any(|&h| self.flag(h, &[])) {
            return Err(8);
        }
        let speed = self.call1(GET_ENTITY_SPEED, &[veh[0], veh[1]]).map_or(0.0, |r| f32::from_bits(r as u32));
        Ok(if speed.is_finite() { speed.abs() } else { 0.0 })
    }

    fn draw(&self, o: &Overlay) {
        let kmh = self.kmh.load(Ordering::Relaxed);
        let (max, major, red, unit, per) = if kmh { (260.0, 20.0, 220.0, "KM/H", KMH_PER_MS) } else { (160.0, 20.0, 140.0, "MPH", MPH_PER_MS) };
        if self.paused() {
            return;
        }
        let mut st = self.shown.lock().unwrap();
        let fresh = st.at.is_some_and(|t| t.elapsed() < Duration::from_millis(250));
        if !st.visible || !fresh {
            st.needle = 0.0;
            return;
        }
        let target = st.speed_ms * per;
        st.needle += (target - st.needle) * 0.25; // ease so it doesn't jitter
        let value = st.needle;
        drop(st);

        let s = o.height / 1080.0;
        let px = |h: f32| {
            let (_, mh) = o.measure("0", 1.0);
            if mh > 0.0 { h * s / mh } else { s }
        };
        let r = 120.0 * s;
        let (cx, cy) = (o.width - 60.0 * s - r, o.height - 70.0 * s - r);
        // dial: 240 degrees, from lower left (210 deg) clockwise to lower right (-30 deg)
        let angle = |v: f32| (210.0 - 240.0 * (v / max).clamp(0.0, 1.0)) * PI / 180.0;
        let at = |a: f32, rad: f32| (cx + rad * a.cos(), cy - rad * a.sin());
        o.rect(cx - r, cy - r, 2.0 * r, 2.0 * r, [0.0, 0.0, 0.0, 0.55], r);
        o.circle(cx, cy, r - 2.0 * s, [1.0, 1.0, 1.0, 0.25], 2.0 * s);
        let white = [1.0, 1.0, 1.0, 0.95];
        let redc = [0.95, 0.2, 0.15, 0.95];
        let mut v = 0.0;
        while v <= max + 0.01 {
            let a = angle(v);
            let is_major = (v / major).fract().abs() < 1e-3;
            let (len, th) = if is_major { (16.0 * s, 3.0 * s) } else { (8.0 * s, 1.5 * s) };
            let (x1, y1) = at(a, r - 8.0 * s);
            let (x2, y2) = at(a, r - 8.0 * s - len);
            o.line(x1, y1, x2, y2, if v >= red { redc } else { white }, th);
            if is_major {
                let (tx, ty) = at(a, r - 44.0 * s);
                let sz = px(if kmh { 13.0 } else { 15.0 });
                let (_, th) = o.measure("0", sz);
                o.text(tx, ty - th / 2.0, &format!("{}", v as u32), sz, if v >= red { redc } else { white }, 1);
            }
            v += major / 4.0;
        }
        // needle
        let a = angle(value);
        let (nx, ny) = at(a, r - 22.0 * s);
        let (bx, by) = at(a + PI, 14.0 * s);
        o.line(bx, by, nx, ny, [1.0, 0.35, 0.1, 1.0], 4.0 * s);
        o.rect(cx - 9.0 * s, cy - 9.0 * s, 18.0 * s, 18.0 * s, [0.85, 0.85, 0.85, 1.0], 9.0 * s);
        // digital readout + unit
        let big = px(30.0);
        o.text(cx, cy + 34.0 * s, &format!("{}", value.round().max(0.0) as u32), big, white, 1);
        o.text(cx, cy + 74.0 * s, unit, px(12.0), [0.8, 0.8, 0.8, 0.9], 1);
    }
}

impl NativeMod for Speedo {
    const HAS_OVERLAY: bool = true;

    fn init(host: Host) -> Result<Self, String> {
        host.log(LogLevel::Info, "speedometer loaded");
        Ok(Self {
            host,
            on: AtomicBool::new(true),
            kmh: AtomicBool::new(false),
            by_name: [AtomicU32::new(0), AtomicU32::new(0)],
            hashes: Mutex::new([0; 2]),
            shown: Mutex::new(Shown::default()),
            last_reason: AtomicU32::new(u32::MAX),
            demo: Mutex::new(None),
        })
    }

    fn register(&self, host: Host) -> Result<(), String> {
        let user = std::ptr::from_ref(self) as usize;
        let cfg = host.config();
        if let Some(id) = cfg.register_bool("show", "Show speedometer", "The dial while you drive.", true, Some(on_show), user) {
            self.on.store(cfg.get_bool(id), Ordering::Relaxed);
        }
        if let Some(id) = cfg.register_choice("units", "Units", "Miles or kilometres per hour.", &["mph", "km/h"], 0, Some(on_units), user) {
            self.kmh.store(cfg.get_choice(id) == 1, Ordering::Relaxed);
        }
        if host
            .actions()
            .action("toggle-speedometer", "Toggle speedometer")
            .description("Shows or hides the speedometer.")
            .default_key(KeyChord::new(inp::VK_F6, 0))
            .on_trigger(on_toggle, user)
            .is_none()
        {
            host.log(LogLevel::Warn, "couldn't register the Toggle speedometer hotkey");
        }
        let natives = host.natives();
        let mut h = self.hashes.lock().unwrap();
        for (i, name) in BY_NAME.iter().enumerate() {
            match natives.resolve(name) {
                Some(x) if natives.exists(x) => {
                    h[i] = x;
                    self.by_name[i].store(1, Ordering::Relaxed);
                }
                _ => host.log(LogLevel::Info, &format!("{name} unknown; not used")),
            }
        }
        Ok(())
    }

    fn tick(&self, frame: u32, _dt: f64, player_ready: bool) {
        if frame % 30 == 0 {
            let f = PathBuf::from(self.host.data_dir()).join("demo");
            let v = std::fs::read_to_string(&f).ok().and_then(|t| t.trim().parse::<f32>().ok());
            *self.demo.lock().unwrap() = v;
        }
        let demo = *self.demo.lock().unwrap();
        let res = match (player_ready, demo) {
            (false, _) => Err(9),
            (true, Some(mph)) if self.on.load(Ordering::Relaxed) && !self.paused() => Ok(mph / MPH_PER_MS),
            (true, _) => self.sample(),
        };
        let reason = match res { Ok(_) => 0, Err(r) => r };
        if self.last_reason.swap(reason, Ordering::Relaxed) != reason {
            let why = ["shown", "turned off", "pause menu", "no player", "on foot", "no vehicle", "first-person car view", "screen faded", "cutscene/switch", "not in the world"];
            self.host.log(LogLevel::Info, &format!("speedometer: {}", why.get(reason as usize).unwrap_or(&"?")));
        }
        let mut st = self.shown.lock().unwrap();
        st.at = Some(Instant::now());
        match res {
            Ok(speed) => {
                st.visible = true;
                st.speed_ms = speed;
            }
            Err(_) => st.visible = false,
        }
    }

    fn overlay(&self, surface: &Overlay) {
        self.draw(surface);
    }
}

fn with(user: usize, f: impl FnOnce(&Speedo)) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if user != 0 {
            // SAFETY: `user` is the live mod registered in `register`.
            f(unsafe { &*(user as *const Speedo) })
        }
    }));
}
unsafe extern "C" fn on_show(user: usize, _id: ConfigId, value: bool) {
    with(user, |m| m.on.store(value, Ordering::Relaxed));
}
unsafe extern "C" fn on_units(user: usize, _id: ConfigId, index: u32) {
    with(user, |m| m.kmh.store(index == 1, Ordering::Relaxed));
}
unsafe extern "C" fn on_toggle(user: usize, _id: ActionId) {
    with(user, |m| {
        let now = !m.on.fetch_xor(true, Ordering::Relaxed);
        m.host.log(LogLevel::Info, if now { "speedometer on (hotkey)" } else { "speedometer off (hotkey)" });
    });
}

declare_mod!(Speedo);
