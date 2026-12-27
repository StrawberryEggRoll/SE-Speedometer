//! SE Speedometer for PengVIn: your speed while you drive, on a dial in the bottom-right corner, at the compass, or both.
//!
//! The script tick asks the title (natives) whether the player is in a vehicle and how fast it goes;
//! the overlay draws it (`dial.rs`): the round dial in the corner, and on request the speed under
//! the title's compass, as a number or on a small wheel. Hidden in the first-person car view (the dashboard has its own),
//! while the pause menu or phone is open, on loading and faded screens, and while the title reports
//! a cutscene or a character switch.
//! On request it also shows the car's name, its model, and the current gear (`vehicles.rs`, `gear.rs`).
//! Settings (Pause > PengVIn > Mods > SE Speedometer): on/off, mph or km/h, dial in the corner, speed
//! at the compass, its size and its position, car name, model and gear; hotkey "Toggle speedometer" (default F8, rebindable there).
//! `moved.rs`: what's left of the versions before 2.2.0, which were called Speedometer.

mod dial;
mod gear;
mod moved;
mod vehicles;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use pengvin_mod::actions::{ActionId, KeyChord};
use pengvin_mod::config::ConfigId;
use pengvin_mod::input as inp;
use pengvin_mod::overlay::Overlay;
use pengvin_mod::{Host, LogLevel, NativeMod, declare_mod};

use dial::Compass;

// The title's natives by their 64-bit hashes, named as in PengVIn's own catalog.
const PLAYER_PED_ID: u64 = 0x6471_F11F_F69D_8A77;
const IS_PED_IN_ANY_VEHICLE: u64 = 0xE2DA_35F4_6685_4298;
const GET_VEHICLE_PED_IS_USING: u64 = 0xE5D1_5782_9F6B_52FE;
const GET_ENTITY_SPEED: u64 = 0x5ACC_207E_0494_5AEF;
const GET_ENTITY_MODEL: u64 = 0x6DEF_2C9A_2589_560C;
// _IS_IN_FULL_FIRST_PERSON_MODE: true exactly in the first-person view, looking back included (checked in the game).
// IS_CINEMATIC_FIRST_PERSON_VEHICLE_INTERIOR_CAM_RENDERING, which 2.0.0 asked, is never true there.
const FIRST_PERSON: u64 = 0x6BA5_5EF6_A2A1_54F5;
const IS_SCREEN_FADED_OUT: u64 = 0x20D0_07B8_0AB8_D37F;
const IS_CUTSCENE_PLAYING: u64 = 0x5729_0336_25ED_A6F2;
const IS_PLAYER_SWITCH_IN_PROGRESS: u64 = 0xAD68_86E2_12DF_34E0;

/// The PE timestamp of the title build 1.0.2.1, the only one `PAUSED` is known for.
const BUILD: u32 = 1_794_606_036;
/// A byte in the title's image, the one PengVIn's Villain Wear reads too: 0 running, 1 pause menu or phone, 2 loading.
const PAUSED: usize = 0x0744_6278;

const OLD_ONE: &str = "SE Speedometer: switch the old Speedometer off.";

#[derive(Default)]
struct Shown {
    visible: bool,
    at: Option<Instant>, // last script tick; the title stops ticking while paused
    speed_ms: f32,
    needle: f32, // smoothed, in display units
    name: String,
    model: String,
    gear: String,
}

struct Drive {
    speed_ms: f32,
    name: String,
    model: String,
    gear: String,
}

struct Speedo {
    host: Host,
    on: AtomicBool,
    kmh: AtomicBool,
    /// The "show" setting, so that the key can change it too.
    show: OnceLock<ConfigId>,
    corner: AtomicBool,
    compass: AtomicU32, // index of the "compass" choice
    at_edge: AtomicBool,
    digital_size: AtomicU32, // index into dial::SIZES
    show_name: AtomicBool,
    show_model: AtomicBool,
    show_gear: AtomicBool,
    shown: Mutex<Shown>,
    last_reason: AtomicU32,
    /// For pictures and tests: `<data dir>/demo`, if it was there at the start. The speed in it, in mph, is shown instead.
    demo: Option<PathBuf>,
    demo_speed: Mutex<Option<f32>>,
    /// The version from before the new name is still switched on: it does the drawing, and the player is told.
    old_one_runs: bool,
    since: OnceLock<Instant>,
    told: AtomicU32,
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
        let mut state = [0u8; 1];
        base != 0 && self.host.title_timestamp() == BUILD && self.host.memory().read(base + PAUSED, &mut state) && state[0] != 0
    }

    fn identify(&self, veh: [u64; 2]) -> (String, String) {
        let hash = self.call1(GET_ENTITY_MODEL, &[veh[0], veh[1]]).unwrap_or(0);
        match vehicles::vehicle_by_key(hash) {
            Some(v) => (v.name.to_owned(), v.model.to_owned()),
            None if hash != 0 => (String::new(), format!("{hash:016X}")),
            None => (String::new(), String::new()),
        }
    }

    fn extras_for(&self, veh: Option<[u64; 2]>, demo: bool) -> (String, String, String) {
        let want_name = self.show_name.load(Ordering::Relaxed);
        let want_model = self.show_model.load(Ordering::Relaxed);
        let want_gear = self.show_gear.load(Ordering::Relaxed);
        if !(want_name || want_model || want_gear) {
            return (String::new(), String::new(), String::new());
        }
        let (name, model) = if demo {
            ("Bravado Banshee".into(), "banshee".into())
        } else if let Some(veh) = veh {
            self.identify(veh)
        } else {
            (String::new(), String::new())
        };
        let gear = if !want_gear {
            String::new()
        } else if demo {
            "Gear 3".into()
        } else {
            gear::label(self.host).map(|g| format!("Gear {g}")).unwrap_or_default()
        };
        (
            if want_name { name } else { String::new() },
            if want_model { model } else { String::new() },
            gear,
        )
    }

    /// What the dial should show this frame: `Ok(speed and extras)` or `Err(reason it's hidden)`.
    fn sample(&self) -> Result<Drive, u32> {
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
        if self.flag(IS_CUTSCENE_PLAYING, &[]) || self.flag(IS_PLAYER_SWITCH_IN_PROGRESS, &[]) {
            return Err(8);
        }
        let speed = self.call1(GET_ENTITY_SPEED, &[veh[0], veh[1]]).map_or(0.0, |r| f32::from_bits(r as u32));
        let (name, model, gear) = self.extras_for(Some(veh), false);
        Ok(Drive {
            speed_ms: if speed.is_finite() { speed.abs() } else { 0.0 },
            name,
            model,
            gear,
        })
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
        let name = st.name.clone();
        let model = st.model.clone();
        let gear = st.gear.clone();
        drop(st);

        let corner = self.corner.load(Ordering::Relaxed);
        dial::extras(o, &name, &model, &gear, corner);
        if corner {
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
        let data = Path::new(host.data_dir());
        let old_one_runs = moved::old_one_runs(data);
        if old_one_runs {
            host.log(LogLevel::Warn, OLD_ONE);
        } else {
            match moved::bring_settings(data) {
                Ok(false) => {}
                Ok(true) => host.log(LogLevel::Info, "the settings of the old version, Speedometer, are here now"),
                Err(why) => host.log(LogLevel::Warn, &format!("can't bring the settings of the old version along: {why}")),
            }
        }
        let demo = Some(data.join("demo")).filter(|f| f.is_file());
        Ok(Self {
            host,
            on: AtomicBool::new(true),
            kmh: AtomicBool::new(false),
            show: OnceLock::new(),
            corner: AtomicBool::new(true),
            compass: AtomicU32::new(0),
            at_edge: AtomicBool::new(false),
            digital_size: AtomicU32::new(dial::DEFAULT_SIZE),
            show_name: AtomicBool::new(false),
            show_model: AtomicBool::new(false),
            show_gear: AtomicBool::new(false),
            shown: Mutex::new(Shown::default()),
            last_reason: AtomicU32::new(u32::MAX),
            demo,
            demo_speed: Mutex::new(None),
            old_one_runs,
            since: OnceLock::new(),
            told: AtomicU32::new(0),
        })
    }

    fn register(&self, host: Host) -> Result<(), String> {
        let user = std::ptr::from_ref(self) as usize;
        let cfg = host.config();
        if let Some(id) = cfg.register_bool("show", "Show speedometer", "Your speed while you drive. Turns everything below on or off.", true, Some(on_show), user) {
            let _ = self.show.set(id);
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
        if let Some(id) = cfg.register_bool("car_name", "Car name", "The car's name above the dial, such as Bravado Banshee.", false, Some(on_name), user) {
            self.show_name.store(cfg.get_bool(id), Ordering::Relaxed);
        }
        if let Some(id) = cfg.register_bool("car_model", "Car model", "The car's model above the dial, such as banshee.", false, Some(on_model), user) {
            self.show_model.store(cfg.get_bool(id), Ordering::Relaxed);
        }
        if let Some(id) = cfg.register_bool("gear", "Current gear", "The gear you are in: R, N, or 1 and up.", false, Some(on_gear), user) {
            self.show_gear.store(cfg.get_bool(id), Ordering::Relaxed);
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
        if !host.natives().exists(PLAYER_PED_ID) {
            host.log(LogLevel::Warn, "this isn't title build 1.0.2.1: there's no speed to show");
        }
        Ok(())
    }

    fn tick(&self, frame: u32, _dt: f64, player_ready: bool) {
        if self.old_one_runs {
            // The character is there before the loading screen is gone, so it's said a few times.
            let told = self.told.load(Ordering::Relaxed);
            if player_ready && told < 4 && self.since.get_or_init(Instant::now).elapsed().as_secs() >= u64::from(told) * 30 {
                self.told.store(told + 1, Ordering::Relaxed);
                self.host.toast(OLD_ONE, 15_000);
            }
            return;
        }
        if let Some(file) = self.demo.as_ref().filter(|_| frame % 30 == 0) {
            *self.demo_speed.lock().unwrap() = std::fs::read_to_string(file).ok().and_then(|t| t.trim().parse().ok());
        }
        let demo = *self.demo_speed.lock().unwrap();
        let res = match (player_ready, demo) {
            (false, _) => Err(9),
            (true, Some(mph)) if self.on.load(Ordering::Relaxed) && !self.paused() => {
                let (name, model, gear) = self.extras_for(None, true);
                Ok(Drive { speed_ms: mph / dial::MPH.per_ms, name, model, gear })
            }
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
            Ok(drive) => {
                st.visible = true;
                st.speed_ms = drive.speed_ms;
                st.name = drive.name;
                st.model = drive.model;
                st.gear = drive.gear;
            }
            Err(_) => {
                st.visible = false;
                st.name.clear();
                st.model.clear();
                st.gear.clear();
            }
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
unsafe extern "C" fn on_name(user: usize, _id: ConfigId, value: bool) {
    with(user, |m| m.show_name.store(value, Ordering::Relaxed));
}
unsafe extern "C" fn on_model(user: usize, _id: ConfigId, value: bool) {
    with(user, |m| m.show_model.store(value, Ordering::Relaxed));
}
unsafe extern "C" fn on_gear(user: usize, _id: ConfigId, value: bool) {
    with(user, |m| m.show_gear.store(value, Ordering::Relaxed));
}
unsafe extern "C" fn on_toggle(user: usize, _id: ActionId) {
    with(user, |m| {
        let now = !m.on.fetch_xor(true, Ordering::Relaxed);
        // The menu then says the same, and it stays that way after a restart.
        if let Some(id) = m.show.get() {
            m.host.config().set_bool(*id, now);
        }
        m.host.log(LogLevel::Info, if now { "speedometer on (hotkey)" } else { "speedometer off (hotkey)" });
    });
}

declare_mod!(Speedo);
