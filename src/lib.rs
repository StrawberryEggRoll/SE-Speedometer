//! Speedometer for PengVIn: an analog dial in the bottom-right corner while you drive.
//!
//! The script tick asks the game (natives) whether the player is in a vehicle and how fast it goes;
//! the overlay draws it (`dial.rs`): the round dial in the corner, and on request the speed under
//! the game's compass, as a number or on a small wheel. Hidden in the first-person car view (the dashboard has its own),
//! while the pause menu or phone is open, on loading and faded screens, and during cutscenes and
//! character switches where the game reports them.
//! Settings (Pause > PengVIn > Mods > Speedometer): on/off, mph or km/h, dial in the corner, speed
//! at the compass and its position; hotkey "Toggle speedometer" (default F8, rebindable there).

mod dial;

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

use dial::Compass;

// 64-bit native hashes for title 1.0.2.1 (same as PengVIn's cheat menu / VISE catalog).
const PLAYER_PED_ID: u64 = 0x6471_F11F_F69D_8A77;
const IS_PED_IN_ANY_VEHICLE: u64 = 0xE2DA_35F4_6685_4298;
const GET_VEHICLE_PED_IS_USING: u64 = 0xE5D1_5782_9F6B_52FE;
const GET_ENTITY_SPEED: u64 = 0x5ACC_207E_0494_5AEF;
// _IS_IN_FULL_FIRST_PERSON_MODE: true exactly in the first-person view, looking back included (checked in the game).
// IS_CINEMATIC_FIRST_PERSON_VEHICLE_INTERIOR_CAM_RENDERING, which 2.0.0 asked, is never true there.
const FIRST_PERSON: u64 = 0x6BA5_5EF6_A2A1_54F5;
const IS_SCREEN_FADED_OUT: u64 = 0x20D0_07B8_0AB8_D37F;
// resolved by name at start (hash unknown to us; skipped if the catalog doesn't know them)
const BY_NAME: [&str; 2] = ["IS_CUTSCENE_PLAYING", "IS_PLAYER_SWITCH_IN_PROGRESS"];

// Pause byte in the title image (game build 1.0.2.1; the same one PengVIn's Villain Wear reads).
/// The title's pause state: 0 running, 1 pause menu or phone, 2 loading/menu transition.
const GAME_PAUSED: usize = 0x0744_6278;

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
    corner: AtomicBool,
    compass: AtomicU32, // index of the "compass" choice
    at_edge: AtomicBool,
    digital_size: AtomicU32, // index into dial::SIZES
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
        if self.flag(FIRST_PERSON, &[]) {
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
        let u = if self.kmh.load(Ordering::Relaxed) { &dial::KMH } else { &dial::MPH };
        if self.paused() {
            return;
        }
        let mut st = self.shown.lock().unwrap();
        let fresh = st.at.is_some_and(|t| t.elapsed() < Duration::from_millis(250));
        if !st.visible || !fresh {
            st.needle = 0.0;
            return;
        }
        st.needle += (st.speed_ms * u.per_ms - st.needle) * 0.25; // ease so it doesn't jitter
        let value = st.needle;
        drop(st);

        if self.corner.load(Ordering::Relaxed) {
            dial::corner(o, u, value);
        }
        let at_edge = self.at_edge.load(Ordering::Relaxed);
        match Compass::from_choice(self.compass.load(Ordering::Relaxed)) {
            Compass::Off => {}
            Compass::Digital => dial::digital(o, u, value, dial::size(self.digital_size.load(Ordering::Relaxed)), at_edge),
            Compass::Wheel => dial::wheel(o, u, value, at_edge),
        }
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
            corner: AtomicBool::new(true),
            compass: AtomicU32::new(0),
            at_edge: AtomicBool::new(false),
            digital_size: AtomicU32::new(dial::DEFAULT_SIZE),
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
        if let Some(id) = cfg.register_bool("show", "Show speedometer", "Your speed while you drive. Turns everything below on or off.", true, Some(on_show), user) {
            self.on.store(cfg.get_bool(id), Ordering::Relaxed);
        }
        if let Some(id) = cfg.register_choice("units", "Units", "Miles or kilometres per hour.", &["mph", "km/h"], 0, Some(on_units), user) {
            self.kmh.store(cfg.get_choice(id) == 1, Ordering::Relaxed);
        }
        if let Some(id) = cfg.register_bool("corner", "Dial in the corner", "The round dial at the bottom right.", true, Some(on_corner), user) {
            self.corner.store(cfg.get_bool(id), Ordering::Relaxed);
        }
        if let Some(id) = cfg.register_choice("compass", "Speed at the compass", "Your speed at the top of the screen too: as a number, or on a small wheel that turns along the compass.", &["Off", "Digital", "Analog wheel"], 0, Some(on_compass), user) {
            self.compass.store(cfg.get_choice(id), Ordering::Relaxed);
        }
        if let Some(id) = cfg.register_choice("digital_size", "Digital number size", "How big the number at the compass is. Only for Digital.", &dial::SIZES.map(|(name, _)| name), dial::DEFAULT_SIZE, Some(on_digital_size), user) {
            self.digital_size.store(cfg.get_choice(id), Ordering::Relaxed);
        }
        if let Some(id) = cfg.register_choice("compass_position", "Compass speed position", "Under the compass, or up at the edge of the screen if you play without the compass.", &["Under the compass", "Top edge"], 0, Some(on_position), user) {
            self.at_edge.store(cfg.get_choice(id) == 1, Ordering::Relaxed);
        }
        if host
            .actions()
            .action("toggle-speedometer", "Toggle speedometer")
            .description("Shows or hides the speedometer.")
            .default_key(KeyChord::new(inp::VK_F8, 0))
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
            (true, Some(mph)) if self.on.load(Ordering::Relaxed) && !self.paused() => Ok(mph / dial::MPH.per_ms),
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
unsafe extern "C" fn on_corner(user: usize, _id: ConfigId, value: bool) {
    with(user, |m| m.corner.store(value, Ordering::Relaxed));
}
unsafe extern "C" fn on_compass(user: usize, _id: ConfigId, index: u32) {
    with(user, |m| m.compass.store(index, Ordering::Relaxed));
}
unsafe extern "C" fn on_digital_size(user: usize, _id: ConfigId, index: u32) {
    with(user, |m| m.digital_size.store(index, Ordering::Relaxed));
}
unsafe extern "C" fn on_position(user: usize, _id: ConfigId, index: u32) {
    with(user, |m| m.at_edge.store(index == 1, Ordering::Relaxed));
}
unsafe extern "C" fn on_toggle(user: usize, _id: ActionId) {
    with(user, |m| {
        let now = !m.on.fetch_xor(true, Ordering::Relaxed);
        m.host.log(LogLevel::Info, if now { "speedometer on (hotkey)" } else { "speedometer off (hotkey)" });
    });
}

declare_mod!(Speedo);
