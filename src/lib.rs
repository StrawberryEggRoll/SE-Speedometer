//! SE Speedometer for PengVIn: your speed while you drive, on a dial in the bottom-right corner, at the compass, or both.
//!
//! The script tick asks the title (natives) whether the player is in a vehicle and how fast it goes;
//! the overlay draws it (`dial.rs`): the round dial in the corner, and on request the speed under
//! the title's compass, as a number or on a small wheel. Hidden in the first-person car view (the dashboard has its own),
//! while the phone is open, on loading and faded screens, and while the title reports
//! a cutscene or a character switch. On the SE Speedometer settings page the corner speedometer
//! stays up, so a layout change can be seen straight away.
//! On request it also shows the car's name, its model, and the current gear (`vehicles.rs`, `gear.rs`).
//! On request it can hold a set speed (`cruise.rs`): the throttle eases up when the car is slow, and
//! the brake eases on when it is fast.
//! Settings (Pause > PengVIn > Mods > SE Speedometer): Show speedometer stays on that page.
//! Settings opens a menu that lists only the options for the current setup. With the dial off,
//! the bottom-right readouts are a centered vertical list, and each line has a numbered spot.
//! Fine adjustments open from that menu.
//! Hotkey "Toggle speedometer"
//! (default F8, rebindable there), "Cruise Control / Tempomat" (default End), and the keys that
//! raise or lower the set speed (default Page Up and Page Down, rebindable there).
//! While that setting is on and you are driving, even after the hold lets go, one D-pad press blinks and a double press works cruise.
//! Easy cruise control swaps that: one press works cruise and a double press blinks.
//! D-pad left sets the current speed, or lowers it if cruise is on. D-pad right takes the set speed again, or raises it if cruise is on.
//! The set speed stays after a brake, and End takes it again. Leaving the car clears it.
//! "Cruise speed step" sets how many mph or km/h each press changes the set speed.
//! Vehicle Controls can show the same Cruise Control toggle on its card.
//! `moved.rs`: what's left of the versions before 2.2.0, which were called Speedometer.

mod adjust;
mod cruise;
mod dial;
mod gear;
mod menu;
mod moved;
mod vehicles;
mod wrap;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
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
    /// The pause menu is open and these values are the layout preview.
    preview: bool,
    at: Option<Instant>, // last script tick; the title stops ticking while paused
    speed_ms: f32,
    needle: f32, // smoothed, in display units
    name: String,
    model: String,
    gear: String,
    cruise: String,
}

struct Drive {
    speed_ms: f32,
    name: String,
    model: String,
    gear: String,
}

#[derive(Clone, Copy, Default)]
struct PadTap {
    prev: u32,
    left: cruise::SideTap,
    right: cruise::SideTap,
}

struct Hold {
    on: bool,
    target_ms: f32,
    /// Set speed kept after a brake or the hotkey, until the player leaves the car.
    saved_ms: f32,
    saved_veh: [u64; 2],
    pedals: cruise::Pedals,
    veh: [u64; 2],
    last_log: Option<Instant>,
    watch: cruise::Watch,
}

struct Speedo {
    host: Host,
    on: AtomicBool,
    kmh: AtomicBool,
    /// The "show" setting, so that the key can change it too.
    show: OnceLock<ConfigId>,
    /// Dynamic or Compatible, so the settings window can save the choice PengVIn will read next launch.
    menu_mode: OnceLock<ConfigId>,
    corner: AtomicBool,
    /// Digital speed in the bottom-right when the round dial is off.
    corner_speed: AtomicBool,
    compass: AtomicU32, // index of the "compass" choice
    at_edge: AtomicBool,
    digital_size: AtomicU32, // index into dial::SIZES
    show_name: AtomicBool,
    show_model: AtomicBool,
    show_gear: AtomicBool,
    name_spot: AtomicU32,
    model_spot: AtomicU32,
    gear_spot: AtomicU32,
    cruise_spot: AtomicU32,
    name_slot: AtomicU32,
    model_slot: AtomicU32,
    gear_slot: AtomicU32,
    cruise_slot: AtomicU32,
    speed_slot: AtomicU32,
    hud_panel: AtomicBool,
    hud_ring: AtomicBool,
    hud_wrap: AtomicBool,
    name_size: AtomicU32,
    model_size: AtomicU32,
    gear_size: AtomicU32,
    cruise_size: AtomicU32,
    name_ox: AtomicI32,
    name_oy: AtomicI32,
    model_ox: AtomicI32,
    model_oy: AtomicI32,
    gear_ox: AtomicI32,
    gear_oy: AtomicI32,
    cruise_ox: AtomicI32,
    cruise_oy: AtomicI32,
    tempomat: AtomicBool,
    /// One D-pad press works cruise, and a double press blinks.
    easy_cruise: AtomicBool,
    /// The Cruise Control setting, so Vehicle Controls can flip it too.
    tempomat_id: OnceLock<ConfigId>,
    /// How many mph or km/h each faster/slower press changes the set speed.
    cruise_step: AtomicU32,
    cruise_toggle: AtomicBool,
    /// Steps to add to the set speed. Positive raises it, negative lowers it.
    cruise_nudge: AtomicI32,
    /// 1 sets the current speed, 2 resumes the saved speed. Written from the pad thread.
    cruise_cmd: AtomicU32,
    /// True while the cruise setting is on and the player is driving, so the pad thread can take the D-pad.
    pad_drive: AtomicBool,
    pad_tap: Mutex<[PadTap; 4]>,
    /// Pedal the tempomat wants this frame, as f32 bits. Read from the pad thread too.
    drive_throttle: AtomicU32,
    drive_brake: AtomicU32,
    key_w: AtomicBool,
    key_s: AtomicBool,
    pwm_w: Mutex<f32>,
    pwm_s: Mutex<f32>,
    hold: Mutex<Hold>,
    shown: Mutex<Shown>,
    last_reason: AtomicU32,
    /// For pictures and tests: `<data dir>/demo`, if it was there at the start. The speed in it, in mph, is shown instead.
    demo: Option<PathBuf>,
    demo_speed: Mutex<Option<f32>>,
    /// Setting ids registered with PengVIn, so the settings page can be recognised.
    setting_ids: Mutex<Vec<u32>>,
    /// Full settings. PengVIn only keeps Show and the Settings button.
    settings: Mutex<adjust::Settings>,
    /// The open settings menu, if one is open.
    page: Mutex<adjust::Page>,
    /// The player closed the menu while still on the SE Speedometer page.
    menu_dismissed: AtomicBool,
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

    fn pause_state(&self) -> u8 {
        let base = self.host.title_base();
        let mut state = [0u8; 1];
        if base != 0 && self.host.title_timestamp() == BUILD && self.host.memory().read(base + PAUSED, &mut state) {
             state[0]
        } else {
             0
        }
    }

    fn paused(&self) -> bool {
        self.pause_state() != 0
    }

    /// The SE Speedometer settings page. The rest of the pause menu, and the phone, stay hidden.
    fn menu_preview(&self) -> bool {
        if self.pause_state() != 1 {
             return false;
        }
        let ids = self.setting_ids.lock().unwrap();
        menu::settings_page_open(&self.host, &ids)
    }

    fn remember(&self, id: ConfigId) {
        self.setting_ids.lock().unwrap().push(id);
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
        let (name, model) = if !(want_name || want_model) {
             (String::new(), String::new())
        } else if demo {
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

    fn cruise_label(&self) -> String {
        let hold = self.hold.lock().unwrap();
        let u = if self.kmh.load(Ordering::Relaxed) { &dial::KMH } else { &dial::MPH };
        // One cruise readout. A saved speed stays on screen as Cruise, not a separate Set mode.
        let speed = if hold.on { hold.target_ms } else { hold.saved_ms };
        if hold.on || speed >= cruise::MIN_MS {
             format!("Cruise {:.0} {}", speed * u.per_ms, u.name)
        } else {
             String::new()
        }
    }

    fn clear_saved(hold: &mut Hold) {
        hold.saved_ms = 0.0;
        hold.saved_veh = [0, 0];
        hold.target_ms = 0.0;
    }

    fn drop_hold(&self, why: &str) {
        let mut hold = self.hold.lock().unwrap();
        if hold.on {
             hold.on = false;
             hold.pedals = cruise::Pedals::default();
             hold.veh = [0, 0];
             hold.last_log = None;
             hold.watch = cruise::Watch::default();
             self.host.log(LogLevel::Info, &format!("tempomat off ({why})"));
        }
        if cruise::forgets_saved_speed(why) && hold.saved_ms > 0.0 {
             Self::clear_saved(&mut hold);
             self.host.log(LogLevel::Info, &format!("tempomat cleared ({why})"));
        }
        drop(hold);
        self.release_drive();
        self.cruise_toggle.store(false, Ordering::Relaxed);
    }

    /// A saved speed lasts only while the player stays in that car.
    fn forget_if_left(&self) {
        let saved_veh = {
             let hold = self.hold.lock().unwrap();
             if hold.on || hold.saved_ms < cruise::MIN_MS {
                 return;
             }
             hold.saved_veh
        };
        let Some(ped) = self.call2(PLAYER_PED_ID, &[]) else {
             self.drop_hold("no player");
             return;
        };
        if !self.flag(IS_PED_IN_ANY_VEHICLE, &[ped[0], ped[1], 0, 0, 0]) {
             self.drop_hold("on foot");
             return;
        }
        let Some(veh) = self.call2(GET_VEHICLE_PED_IS_USING, &[ped[0], ped[1], 0]) else {
             self.drop_hold("no vehicle");
             return;
        };
        if veh != saved_veh || !cruise::driving(self.host, ped, veh) {
             self.drop_hold("left the car");
        }
    }

    fn pedal_bits(v: f32) -> u32 {
        let v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
        v.to_bits()
    }

    fn pedal_of(bits: u32) -> f32 {
        let v = f32::from_bits(bits);
        if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 }
    }

    fn set_drive(&self, throttle: f32, brake: f32) {
        self.drive_throttle.store(Self::pedal_bits(throttle), Ordering::Relaxed);
        self.drive_brake.store(Self::pedal_bits(brake), Ordering::Relaxed);
    }

    fn hold_key(&self, vk: u8, flag: &AtomicBool, down: bool) {
        if flag.load(Ordering::Relaxed) == down {
             return;
        }
        if self.host.input_ext().inject_key(vk, down) {
             flag.store(down, Ordering::Relaxed);
        }
    }

    fn release_drive(&self) {
        self.set_drive(0.0, 0.0);
        self.hold_key(inp::VK_W, &self.key_w, false);
        self.hold_key(inp::VK_S, &self.key_s, false);
        *self.pwm_w.lock().unwrap() = 0.0;
        *self.pwm_s.lock().unwrap() = 0.0;
    }

    /// True when the player is braking. Injected keys are not in `is_key_down`, so S here is the player's.
    fn player_braking(&self) -> bool {
        let input = self.host.input();
        if input.is_key_down(inp::VK_S) || input.is_key_down(inp::VK_SPACE) {
             return true;
        }
        if input.pad_state(0).is_some_and(|pad| pad.left_trigger >= 0.18) {
             return true;
        }
        // The title's brake control also rises for the tempomat's own S and SET_CONTROL.
        if self.key_s.load(Ordering::Relaxed) || Self::pedal_of(self.drive_brake.load(Ordering::Relaxed)) > 0.02 {
             return false;
        }
        cruise::player_pedals(self.host).brake >= 0.18
    }

    fn player_throttle(&self) -> f32 {
        let input = self.host.input();
        if input.is_key_down(inp::VK_W) {
             return 1.0;
        }
        if let Some(pad) = input.pad_state(0) {
             if pad.right_trigger >= 0.08 {
                 return pad.right_trigger;
             }
        }
        // The title's accelerate control also rises for the tempomat's own W and SET_CONTROL.
        if self.key_w.load(Ordering::Relaxed) || Self::pedal_of(self.drive_throttle.load(Ordering::Relaxed)) > 0.02 {
             return 0.0;
        }
        cruise::player_pedals(self.host).throttle
    }

    fn apply_drive(&self, pedals: cruise::Pedals, dt: f32) {
        let player_throttle = self.player_throttle();
        let throttle = if player_throttle > pedals.throttle { 0.0 } else { pedals.throttle };
        let brake = if self.player_braking() { 0.0 } else { pedals.brake };
        self.set_drive(throttle, brake);
        let player_w = self.host.input().is_key_down(inp::VK_W);
        let want_w = !player_w && cruise::pwm_on(throttle, &mut self.pwm_w.lock().unwrap(), dt);
        let want_s = cruise::pwm_on(brake, &mut self.pwm_s.lock().unwrap(), dt);
        self.hold_key(inp::VK_W, &self.key_w, want_w);
        self.hold_key(inp::VK_S, &self.key_s, want_s);
        cruise::hold(
             self.host,
             cruise::Pedals { throttle, brake, trim: 0.0 },
             cruise::Pedals { throttle: player_throttle, brake: 0.0, trim: 0.0 },
        );
    }

    fn tick_hold(&self, dt: f64, player_ready: bool) {
        if self.cruise_toggle.swap(false, Ordering::Relaxed) {
             self.toggle_hold();
        }
        match self.cruise_cmd.swap(0, Ordering::Relaxed) {
             1 => self.set_current(),
             2 => self.resume_saved(),
             _ => {}
        }
        if !self.tempomat.load(Ordering::Relaxed) {
             self.pad_drive.store(false, Ordering::Relaxed);
             self.drop_hold("turned off");
             return;
        }
        self.pad_drive.store(player_ready && !self.paused() && self.in_driver_seat(), Ordering::Relaxed);
        let mut hold = self.hold.lock().unwrap();
        if !hold.on {
             drop(hold);
             self.cruise_nudge.store(0, Ordering::Relaxed);
             if player_ready {
                 self.forget_if_left();
             }
             return;
        }
        let nudge = self.cruise_nudge.swap(0, Ordering::Relaxed);
        if nudge != 0 {
             let step = cruise::step_ms(self.cruise_step.load(Ordering::Relaxed), self.kmh.load(Ordering::Relaxed));
             let next = (hold.target_ms + nudge as f32 * step).clamp(cruise::MIN_MS, cruise::MAX_MS);
             if (next - hold.target_ms).abs() > 0.01 {
                 hold.target_ms = next;
                 hold.saved_ms = next;
                 self.host.log(LogLevel::Info, &format!("tempomat set {next:.1} m/s"));
             }
        }
        if !player_ready || self.paused() {
             drop(hold);
             self.drop_hold("pause menu");
             return;
        }
        let Some(ped) = self.call2(PLAYER_PED_ID, &[]) else {
             drop(hold);
             self.drop_hold("no player");
             return;
        };
        if !self.flag(IS_PED_IN_ANY_VEHICLE, &[ped[0], ped[1], 0, 0, 0]) {
             drop(hold);
             self.drop_hold("on foot");
             return;
        }
        let Some(veh) = self.call2(GET_VEHICLE_PED_IS_USING, &[ped[0], ped[1], 0]) else {
             drop(hold);
             self.drop_hold("no vehicle");
             return;
        };
        if veh != hold.veh || !cruise::driving(self.host, ped, veh) {
             drop(hold);
             self.drop_hold("left the car");
             return;
        }
        if gear::label(self.host).as_deref() == Some("R") {
             drop(hold);
             self.drop_hold("reverse");
             return;
        }
        if self.player_braking() {
             drop(hold);
             self.drop_hold("brake");
             return;
        }
        let speed = self.call1(GET_ENTITY_SPEED, &[veh[0], veh[1]]).map_or(0.0, |r| f32::from_bits(r as u32));
        let speed = if speed.is_finite() { speed.abs() } else { 0.0 };
        let target = hold.target_ms;
        let throttle = hold.pedals.throttle;
        if let Some(why) = cruise::watch_step(&mut hold.watch, speed, target, throttle, dt as f32) {
             drop(hold);
             self.drop_hold(why);
             return;
        }
        hold.pedals = cruise::approach(speed, target, dt as f32, hold.pedals);
        let pedals = hold.pedals;
        let due = hold.last_log.is_none_or(|t| t.elapsed() >= Duration::from_millis(400));
        if due {
             hold.last_log = Some(Instant::now());
        }
        drop(hold);
        if due {
             self.host.log(
                 LogLevel::Info,
                 &format!(
                     "tempomat hold {speed:.1} / {target:.1} m/s throttle {:.2} brake {:.2}",
                     pedals.throttle, pedals.brake
                 ),
             );
        }
        self.apply_drive(pedals, dt as f32);
    }

    fn cruise_link_path(&self) -> PathBuf {
        Path::new(self.host.data_dir()).join("cruise-link")
    }

    fn write_cruise_link(&self) {
        let enabled = if self.tempomat.load(Ordering::Relaxed) { 1 } else { 0 };
        let _ = std::fs::write(self.cruise_link_path(), format!("enabled={enabled}\n"));
    }

    /// Vehicle Controls asks for a flip by writing `cruise-toggle`, or a value by writing `cruise-set`.
    fn take_cruise_request(&self) {
        let dir = Path::new(self.host.data_dir());
        let toggle = dir.join("cruise-toggle");
        let set = dir.join("cruise-set");
        let mut want = None;
        if toggle.is_file() {
             let _ = std::fs::remove_file(&toggle);
             want = Some(!self.tempomat.load(Ordering::Relaxed));
        }
        if let Ok(text) = std::fs::read_to_string(&set) {
             let _ = std::fs::remove_file(&set);
             let trimmed = text.trim();
             want = Some(trimmed == "1" || trimmed.eq_ignore_ascii_case("true") || trimmed.eq_ignore_ascii_case("on"));
        }
        let Some(want) = want else { return };
        if want == self.tempomat.load(Ordering::Relaxed) {
             self.write_cruise_link();
             return;
        }
        self.tempomat.store(want, Ordering::Relaxed);
        {
             let mut settings = self.settings.lock().unwrap();
             settings.tempomat = want;
        }
        self.save_settings();
        if !want {
             self.pad_drive.store(false, Ordering::Relaxed);
             self.drop_hold("turned off");
        }
        if let Some(id) = self.tempomat_id.get() {
             self.host.config().set_bool(*id, want);
        }
        self.write_cruise_link();
        self.host.log(LogLevel::Info, if want { "tempomat on (vehicle controls)" } else { "tempomat off (vehicle controls)" });
    }

    fn in_driver_seat(&self) -> bool {
        let Some(ped) = self.call2(PLAYER_PED_ID, &[]) else { return false };
        if !self.flag(IS_PED_IN_ANY_VEHICLE, &[ped[0], ped[1], 0, 0, 0]) {
             return false;
        }
        let Some(veh) = self.call2(GET_VEHICLE_PED_IS_USING, &[ped[0], ped[1], 0]) else { return false };
        veh != [0, 0] && cruise::driving(self.host, ped, veh)
    }

    fn drive_target(&self) -> Option<([u64; 2], f32)> {
        if self.paused() || !cruise::natives_ready(self.host) {
             return None;
        }
        let Some(ped) = self.call2(PLAYER_PED_ID, &[]) else { return None };
        if !self.flag(IS_PED_IN_ANY_VEHICLE, &[ped[0], ped[1], 0, 0, 0]) {
             return None;
        }
        let Some(veh) = self.call2(GET_VEHICLE_PED_IS_USING, &[ped[0], ped[1], 0]) else { return None };
        if veh == [0, 0] || !cruise::driving(self.host, ped, veh) {
             return None;
        }
        if gear::label(self.host).as_deref() == Some("R") {
             return None;
        }
        let speed = self.call1(GET_ENTITY_SPEED, &[veh[0], veh[1]]).map_or(0.0, |r| f32::from_bits(r as u32));
        let speed = if speed.is_finite() { speed.abs() } else { 0.0 };
        Some((veh, speed))
    }

    fn begin_hold(&self, veh: [u64; 2], target: f32, speed: f32, resumed: bool) {
        let mut hold = self.hold.lock().unwrap();
        hold.on = true;
        hold.target_ms = target;
        hold.saved_ms = target;
        hold.saved_veh = veh;
        hold.pedals = cruise::Pedals::default();
        hold.veh = veh;
        hold.last_log = None;
        hold.watch = cruise::Watch::start(speed);
        drop(hold);
        if resumed {
             self.host.log(LogLevel::Info, &format!("tempomat resume {target:.1} m/s"));
        } else {
             self.host.log(LogLevel::Info, &format!("tempomat on {target:.1} m/s"));
        }
    }

    fn toggle_hold(&self) {
        if !self.tempomat.load(Ordering::Relaxed) {
             self.host.log(LogLevel::Info, "tempomat is off in the settings");
             return;
        }
        let holding = self.hold.lock().unwrap().on;
        if holding {
             self.drop_hold("hotkey");
             return;
        }
        let Some((veh, speed)) = self.drive_target() else { return };
        let saved = {
             let hold = self.hold.lock().unwrap();
             if hold.saved_veh == veh { hold.saved_ms } else { 0.0 }
        };
        let Some(target) = cruise::engage_target(saved, speed) else {
             self.host.log(LogLevel::Info, "tempomat needs a bit more speed");
             return;
        };
        self.begin_hold(veh, target, speed, saved >= cruise::MIN_MS);
    }

    /// D-pad left, while cruise is off: hold the current speed, even if a speed is already saved.
    fn set_current(&self) {
        if !self.tempomat.load(Ordering::Relaxed) || self.hold.lock().unwrap().on {
             return;
        }
        let Some((veh, speed)) = self.drive_target() else { return };
        let Some(target) = cruise::set_target(speed) else {
             self.host.log(LogLevel::Info, "tempomat needs a bit more speed");
             return;
        };
        self.begin_hold(veh, target, speed, false);
    }

    /// D-pad right, while cruise is off: take the saved speed again.
    fn resume_saved(&self) {
        if !self.tempomat.load(Ordering::Relaxed) || self.hold.lock().unwrap().on {
             return;
        }
        let Some((veh, speed)) = self.drive_target() else { return };
        let saved = {
             let hold = self.hold.lock().unwrap();
             if hold.saved_veh == veh { hold.saved_ms } else { 0.0 }
        };
        if saved < cruise::MIN_MS {
             self.host.log(LogLevel::Info, "tempomat has no saved speed");
             return;
        }
        if speed < cruise::MIN_MS {
             self.host.log(LogLevel::Info, "tempomat needs a bit more speed");
             return;
        }
        self.begin_hold(veh, saved.clamp(cruise::MIN_MS, cruise::MAX_MS), speed, true);
    }

    fn draw(&self, o: &Overlay) {
        let u = if self.kmh.load(Ordering::Relaxed) { &dial::KMH } else { &dial::MPH };
        if self.menu_preview() {
             self.draw_menu(o, u);
             return;
        }
        if self.paused() {
             return;
        }
        let mut st = self.shown.lock().unwrap();
        let fresh = st.at.is_some_and(|t| t.elapsed() < Duration::from_millis(250));
        if !fresh {
             st.needle = 0.0;
             return;
        }
        if !st.visible {
             let cruise = st.cruise.clone();
             drop(st);
             if !cruise.is_empty() {
                 self.draw_extras(o, "", "", "", &cruise, None);
             }
             return;
        }
        st.needle += (st.speed_ms * u.per_ms - st.needle) * 0.25; // ease so it doesn't jitter
        let value = st.needle;
        let name = st.name.clone();
        let model = st.model.clone();
        let gear = st.gear.clone();
        let cruise = st.cruise.clone();
        drop(st);

        self.draw_corner(o, u, value);
        self.draw_extras(o, &name, &model, &gear, &cruise, Some(value));
        let at_edge = self.at_edge.load(Ordering::Relaxed);
        match Compass::from_choice(self.compass.load(Ordering::Relaxed)) {
             Compass::Off => {}
             Compass::Digital => dial::digital(o, u, value, dial::size(self.digital_size.load(Ordering::Relaxed)), at_edge),
             Compass::Wheel => dial::wheel(o, u, value, at_edge),
        }
    }

    /// The corner dial and its lines, kept up on the SE Speedometer settings page so a change shows at once.
    fn draw_menu(&self, o: &Overlay, u: &dial::Units) {
        if !self.on.load(Ordering::Relaxed) {
             return;
        }
        let st = self.shown.lock().unwrap();
        let value = if st.preview { st.speed_ms * u.per_ms } else { 42.0 };
        let name = if st.preview { st.name.clone() } else { "Bravado Banshee".into() };
        let model = if st.preview { st.model.clone() } else { "banshee".into() };
        let gear = if st.preview { st.gear.clone() } else { "Gear 3".into() };
        let mut cruise = st.cruise.clone();
        drop(st);
        if cruise.is_empty() && self.tempomat.load(Ordering::Relaxed) {
             cruise = format!("Cruise 62 {}", u.name);
        }
        self.draw_corner(o, u, value);
        self.draw_extras(o, &name, &model, &gear, &cruise, Some(value));
    }

    fn draw_corner(&self, o: &Overlay, u: &dial::Units, value: f32) {
        if self.corner.load(Ordering::Relaxed) {
             dial::corner(o, u, value);
        }
    }

    fn draw_extras(&self, o: &Overlay, name: &str, model: &str, gear: &str, cruise: &str, speed: Option<f32>) {
        let mut lines = Vec::new();
        let corner = self.corner.load(Ordering::Relaxed);
        let drawn_speed = if !corner && self.corner_speed.load(Ordering::Relaxed) {
             speed.map(|value| {
                 let u = if self.kmh.load(Ordering::Relaxed) { &dial::KMH } else { &dial::MPH };
                 dial::speed_line(u, value)
             })
        } else {
             None
        };
        if self.show_name.load(Ordering::Relaxed) {
             lines.push(dial::Extra {
                 text: name,
                 size: self.name_size.load(Ordering::Relaxed) as f32,
                 color: dial::NAME_COLOR,
                 spot: dial::Spot::from_choice(self.name_spot.load(Ordering::Relaxed)),
                 slot: self.name_slot.load(Ordering::Relaxed),
                 ox: self.name_ox.load(Ordering::Relaxed) as f32,
                 oy: self.name_oy.load(Ordering::Relaxed) as f32,
             });
        }
        if self.show_model.load(Ordering::Relaxed) {
             lines.push(dial::Extra {
                 text: model,
                 size: self.model_size.load(Ordering::Relaxed) as f32,
                 color: dial::MODEL_COLOR,
                 spot: dial::Spot::from_choice(self.model_spot.load(Ordering::Relaxed)),
                 slot: self.model_slot.load(Ordering::Relaxed),
                 ox: self.model_ox.load(Ordering::Relaxed) as f32,
                 oy: self.model_oy.load(Ordering::Relaxed) as f32,
             });
        }
        if self.show_gear.load(Ordering::Relaxed) {
             lines.push(dial::Extra {
                 text: gear,
                 size: self.gear_size.load(Ordering::Relaxed) as f32,
                 color: dial::GEAR_COLOR,
                 spot: dial::Spot::from_choice(self.gear_spot.load(Ordering::Relaxed)),
                 slot: self.gear_slot.load(Ordering::Relaxed),
                 ox: self.gear_ox.load(Ordering::Relaxed) as f32,
                 oy: self.gear_oy.load(Ordering::Relaxed) as f32,
             });
        }
        lines.push(dial::Extra {
             text: cruise,
             size: self.cruise_size.load(Ordering::Relaxed) as f32,
             color: dial::CRUISE_COLOR,
             spot: dial::Spot::from_choice(self.cruise_spot.load(Ordering::Relaxed)),
             slot: self.cruise_slot.load(Ordering::Relaxed),
             ox: self.cruise_ox.load(Ordering::Relaxed) as f32,
             oy: self.cruise_oy.load(Ordering::Relaxed) as f32,
        });
        if !corner {
            if let Some((text, color)) = drawn_speed.as_ref() {
                 lines.push(dial::Extra {
                     text,
                     size: dial::SPEED_SIZE,
                     color: *color,
                     spot: dial::Spot::Center,
                     slot: self.speed_slot.load(Ordering::Relaxed),
                     ox: 0.0,
                     oy: 0.0,
                 });
            }
        }
        dial::extras(o, &lines, self.corner.load(Ordering::Relaxed), self.hud_panel.load(Ordering::Relaxed), self.hud_wrap.load(Ordering::Relaxed), self.hud_ring.load(Ordering::Relaxed));
    }

    /// What the menu preview shows: the car you are in, or a stand-in if you are on foot.
    fn preview_drive(&self) -> Drive {
        let placeholder = Drive {
             speed_ms: 42.0 / dial::MPH.per_ms,
             name: "Bravado Banshee".into(),
             model: "banshee".into(),
             gear: "Gear 3".into(),
        };
        let Some(ped) = self.call2(PLAYER_PED_ID, &[]) else { return placeholder };
        if !self.flag(IS_PED_IN_ANY_VEHICLE, &[ped[0], ped[1], 0, 0, 0]) {
             return placeholder;
        }
        let Some(veh) = self.call2(GET_VEHICLE_PED_IS_USING, &[ped[0], ped[1], 0]) else { return placeholder };
        if veh == [0, 0] {
             return placeholder;
        }
        let speed = self.call1(GET_ENTITY_SPEED, &[veh[0], veh[1]]).map_or(0.0, |r| f32::from_bits(r as u32));
        let (name, model, gear) = self.extras_for(Some(veh), false);
        Drive {
             speed_ms: if speed.is_finite() { speed.abs() } else { 0.0 },
             name,
             model,
             gear,
        }
    }

    fn apply_pad_cruise(&self, action: cruise::PadCruise) {
        match action {
             cruise::PadCruise::Slower => {
                 self.cruise_nudge.fetch_sub(1, Ordering::Relaxed);
             }
             cruise::PadCruise::Faster => {
                 self.cruise_nudge.fetch_add(1, Ordering::Relaxed);
             }
             cruise::PadCruise::SetCurrent => self.cruise_cmd.store(1, Ordering::Relaxed),
             cruise::PadCruise::Resume => self.cruise_cmd.store(2, Ordering::Relaxed),
             cruise::PadCruise::None => {}
        }
    }

    fn apply_layout(&self, layout: adjust::Layout) {
        self.digital_size.store(layout.digital_size, Ordering::Relaxed);
        self.name_size.store(layout.name_size, Ordering::Relaxed);
        self.model_size.store(layout.model_size, Ordering::Relaxed);
        self.gear_size.store(layout.gear_size, Ordering::Relaxed);
        self.cruise_size.store(layout.cruise_size, Ordering::Relaxed);
        self.name_ox.store(layout.name_ox, Ordering::Relaxed);
        self.name_oy.store(layout.name_oy, Ordering::Relaxed);
        self.model_ox.store(layout.model_ox, Ordering::Relaxed);
        self.model_oy.store(layout.model_oy, Ordering::Relaxed);
        self.gear_ox.store(layout.gear_ox, Ordering::Relaxed);
        self.gear_oy.store(layout.gear_oy, Ordering::Relaxed);
        self.cruise_ox.store(layout.cruise_ox, Ordering::Relaxed);
        self.cruise_oy.store(layout.cruise_oy, Ordering::Relaxed);
    }

    fn apply_settings(&self, settings: adjust::Settings) {
        let was_tempomat = self.tempomat.load(Ordering::Relaxed);
        let was_compatible = self.settings.lock().unwrap().compatible;
        self.on.store(settings.show, Ordering::Relaxed);
        self.kmh.store(settings.kmh, Ordering::Relaxed);
        self.corner.store(settings.corner, Ordering::Relaxed);
        self.corner_speed.store(settings.corner_speed, Ordering::Relaxed);
        self.compass.store(settings.compass, Ordering::Relaxed);
        self.at_edge.store(settings.at_edge, Ordering::Relaxed);
        self.show_name.store(settings.show_name, Ordering::Relaxed);
        self.show_model.store(settings.show_model, Ordering::Relaxed);
        self.show_gear.store(settings.show_gear, Ordering::Relaxed);
        self.name_spot.store(settings.name_spot, Ordering::Relaxed);
        self.model_spot.store(settings.model_spot, Ordering::Relaxed);
        self.gear_spot.store(settings.gear_spot, Ordering::Relaxed);
        self.cruise_spot.store(settings.cruise_spot, Ordering::Relaxed);
        self.name_slot.store(settings.name_slot, Ordering::Relaxed);
        self.model_slot.store(settings.model_slot, Ordering::Relaxed);
        self.gear_slot.store(settings.gear_slot, Ordering::Relaxed);
        self.cruise_slot.store(settings.cruise_slot, Ordering::Relaxed);
        self.speed_slot.store(settings.speed_slot, Ordering::Relaxed);
        self.hud_panel.store(settings.hud_panel, Ordering::Relaxed);
        self.hud_ring.store(settings.hud_ring, Ordering::Relaxed);
        self.hud_wrap.store(settings.hud_wrap, Ordering::Relaxed);
        self.tempomat.store(settings.tempomat, Ordering::Relaxed);
        self.easy_cruise.store(settings.easy_cruise, Ordering::Relaxed);
        self.cruise_step.store(settings.cruise_step, Ordering::Relaxed);
        self.apply_layout(settings.layout);
        *self.settings.lock().unwrap() = settings;
        if was_tempomat && !settings.tempomat {
             self.pad_drive.store(false, Ordering::Relaxed);
             self.drop_hold("turned off");
        }
        if was_tempomat != settings.tempomat {
             self.write_cruise_link();
        }
        if let Some(id) = self.show.get() {
             self.host.config().set_bool(*id, settings.show);
        }
        if was_compatible != settings.compatible {
             if let Some(id) = self.menu_mode.get() {
                 self.host.config().set_choice(*id, u32::from(settings.compatible));
             }
             self.host.toast("Settings menu changes the next time the game starts.", 6_000);
        }
        if let Err(why) = settings.save(Path::new(self.host.data_dir())) {
             self.host.log(LogLevel::Warn, &format!("can't save the speedometer settings: {why}"));
        }
    }

    fn register_compatible(&self, user: usize) {
        let cfg = self.host.config();
        let settings = *self.settings.lock().unwrap();
        let layout = settings.layout;
        if let Some(id) = cfg.register_choice("units", "Units", "Miles or kilometres per hour.", &["mph", "km/h"], u32::from(settings.kmh), Some(on_units), user) {
             self.remember(id);
        }
        if let Some(id) = cfg.register_bool("corner", "Dial in the corner", "The round dial at the bottom right.", settings.corner, Some(on_corner), user) {
             self.remember(id);
        }
        if let Some(id) = cfg.register_bool("corner_speed", "Bottom-right speed", "The digital speed in the bottom-right when the round dial is off.", settings.corner_speed, Some(on_corner_speed), user) {
             self.remember(id);
        }
        if let Some(id) = cfg.register_choice("compass", "Speed at the compass", "Your speed at the top of the screen too: as a number, or on a small wheel that turns along the compass.", &["Off", "Digital", "Analog wheel"], settings.compass, Some(on_compass), user) {
             self.remember(id);
        }
        if let Some(id) = cfg.register_int("digital_size", "Digital number size", "The size of the number at the compass.", layout.digital_size as i64, 0, dial::SIZES.len() as i64 - 1, 1, Some(on_digital_size), user) {
             self.remember(id);
        }
        if let Some(id) = cfg.register_choice("compass_position", "Compass speed position", "Under the compass, or up at the edge of the screen if you play without the compass.", &["Under the compass", "Top edge"], u32::from(settings.at_edge), Some(on_position), user) {
             self.remember(id);
        }
        if let Some(id) = cfg.register_bool("car_name", "Car name", "The car's name, such as Bravado Banshee.", settings.show_name, Some(on_name), user) {
             self.remember(id);
        }
        if let Some(id) = cfg.register_choice("name_spot", "Car name position", "Where the car name sits around the dial.", &dial::SPOTS, settings.name_spot, Some(on_name_spot), user) {
             self.remember(id);
        }
        if let Some(id) = cfg.register_int("name_size", "Car name size", "Car name text size, from 10 to 32.", layout.name_size as i64, 10, 32, 1, Some(on_name_size), user) {
             self.remember(id);
        }
        if let Some(id) = cfg.register_int("name_ox", "Car name left / right", "Moves the car name left or right.", layout.name_ox as i64, dial::OFFSET_MIN, dial::OFFSET_MAX, 1, Some(on_name_ox), user) {
             self.remember(id);
        }
        if let Some(id) = cfg.register_int("name_oy", "Car name up / down", "Moves the car name up or down.", layout.name_oy as i64, dial::OFFSET_MIN, dial::OFFSET_MAX, 1, Some(on_name_oy), user) {
             self.remember(id);
        }
        if let Some(id) = cfg.register_bool("car_model", "Car model", "The car's model, such as banshee.", settings.show_model, Some(on_model), user) {
             self.remember(id);
        }
        if let Some(id) = cfg.register_choice("model_spot", "Car model position", "Where the car model sits around the dial.", &dial::SPOTS, settings.model_spot, Some(on_model_spot), user) {
             self.remember(id);
        }
        if let Some(id) = cfg.register_int("model_size", "Car model size", "Car model text size, from 10 to 32.", layout.model_size as i64, 10, 32, 1, Some(on_model_size), user) {
             self.remember(id);
        }
        if let Some(id) = cfg.register_int("model_ox", "Car model left / right", "Moves the car model left or right.", layout.model_ox as i64, dial::OFFSET_MIN, dial::OFFSET_MAX, 1, Some(on_model_ox), user) {
             self.remember(id);
        }
        if let Some(id) = cfg.register_int("model_oy", "Car model up / down", "Moves the car model up or down.", layout.model_oy as i64, dial::OFFSET_MIN, dial::OFFSET_MAX, 1, Some(on_model_oy), user) {
             self.remember(id);
        }
        if let Some(id) = cfg.register_bool("gear", "Current gear", "The gear you are in: R, N, or 1 and up.", settings.show_gear, Some(on_gear), user) {
             self.remember(id);
        }
        if let Some(id) = cfg.register_choice("gear_spot", "Gear position", "Where the current gear sits around the dial.", &dial::SPOTS, settings.gear_spot, Some(on_gear_spot), user) {
             self.remember(id);
        }
        if let Some(id) = cfg.register_int("gear_size", "Gear size", "Gear text size, from 10 to 32.", layout.gear_size as i64, 10, 32, 1, Some(on_gear_size), user) {
             self.remember(id);
        }
        if let Some(id) = cfg.register_int("gear_ox", "Gear left / right", "Moves the gear left or right.", layout.gear_ox as i64, dial::OFFSET_MIN, dial::OFFSET_MAX, 1, Some(on_gear_ox), user) {
             self.remember(id);
        }
        if let Some(id) = cfg.register_int("gear_oy", "Gear up / down", "Moves the gear up or down.", layout.gear_oy as i64, dial::OFFSET_MIN, dial::OFFSET_MAX, 1, Some(on_gear_oy), user) {
             self.remember(id);
        }
        if let Some(id) = cfg.register_choice("cruise_spot", "Cruise control position", "Where the cruise speed sits around the dial.", &dial::SPOTS, settings.cruise_spot, Some(on_cruise_spot), user) {
             self.remember(id);
        }
        if let Some(id) = cfg.register_choice("name_slot", "Car name spot", "With the dial off, Spot 1 is the top line and each later spot sits below it. An empty spot leaves a gap.", &dial::SLOTS, settings.name_slot, Some(on_name_slot), user) {
             self.remember(id);
        }
        if let Some(id) = cfg.register_choice("model_slot", "Car model spot", "With the dial off, Spot 1 is the top line and each later spot sits below it. An empty spot leaves a gap.", &dial::SLOTS, settings.model_slot, Some(on_model_slot), user) {
             self.remember(id);
        }
        if let Some(id) = cfg.register_choice("gear_slot", "Gear spot", "With the dial off, Spot 1 is the top line and each later spot sits below it. An empty spot leaves a gap.", &dial::SLOTS, settings.gear_slot, Some(on_gear_slot), user) {
             self.remember(id);
        }
        if let Some(id) = cfg.register_choice("cruise_slot", "Cruise control spot", "With the dial off, Spot 1 is the top line and each later spot sits below it. An empty spot leaves a gap.", &dial::SLOTS, settings.cruise_slot, Some(on_cruise_slot), user) {
             self.remember(id);
        }
        if let Some(id) = cfg.register_choice("speed_slot", "Speed spot", "With the dial off, Spot 1 is the top line and each later spot sits below it. An empty spot leaves a gap.", &dial::SLOTS, settings.speed_slot, Some(on_speed_slot), user) {
             self.remember(id);
        }
        if let Some(id) = cfg.register_int("cruise_size", "Cruise control size", "Cruise text size, from 10 to 32.", layout.cruise_size as i64, 10, 32, 1, Some(on_cruise_size), user) {
             self.remember(id);
        }
        if let Some(id) = cfg.register_int("cruise_ox", "Cruise control left / right", "Moves the cruise line left or right.", layout.cruise_ox as i64, dial::OFFSET_MIN, dial::OFFSET_MAX, 1, Some(on_cruise_ox), user) {
             self.remember(id);
        }
        if let Some(id) = cfg.register_int("cruise_oy", "Cruise control up / down", "Moves the cruise line up or down.", layout.cruise_oy as i64, dial::OFFSET_MIN, dial::OFFSET_MAX, 1, Some(on_cruise_oy), user) {
             self.remember(id);
        }
        if let Some(id) = cfg.register_choice("hud_panel", "Transparent background", "A see-through plate behind the lines. With the dial off, each line has its own plate.", &["Off", "On"], u32::from(settings.hud_panel), Some(on_hud_panel), user) {
             self.remember(id);
        }
        if let Some(id) = cfg.register_choice("hud_ring", "Background around the speedometer", "With Transparent background on, one see-through ring around the speedometer.", &["Off", "On"], u32::from(settings.hud_ring), Some(on_hud_ring), user) {
             self.remember(id);
        }
        if let Some(id) = cfg.register_choice("hud_wrap", "Wrap around the speedometer", "Curve the name, model, gear and cruise lines around the dial.", &["Off", "On"], u32::from(settings.hud_wrap), Some(on_hud_wrap), user) {
             self.remember(id);
        }
        if let Some(id) = cfg.register_bool("tempomat", "Cruise Control / Tempomat", "Holds the speed you set. While this setting is on and you are driving, one D-pad press blinks and a double press works cruise, including after the hold lets go. Easy cruise control swaps that.", settings.tempomat, Some(on_tempomat), user) {
             self.remember(id);
             let _ = self.tempomat_id.set(id);
        }
        if let Some(id) = cfg.register_bool("easy_cruise", "Easy cruise control", "On: one D-pad press works cruise, and a double press blinks. Off: one press blinks, and a double press works cruise.", settings.easy_cruise, Some(on_easy_cruise), user) {
             self.remember(id);
        }
        if let Some(id) = cfg.register_int("cruise_step", "Cruise speed step", "How many mph or km/h each press raises or lowers the set speed.", settings.cruise_step as i64, 1, 20, 1, Some(on_cruise_step), user) {
             self.remember(id);
        }
        if let Some(id) = cfg.register_button("cruise_defaults", "Cruise controls", "Puts the cruise controls back to the defaults. End sets, resumes, or turns cruise off. Page Up and Page Down change the set speed. The change applies the next time the game starts.", on_cruise_defaults, user) {
             self.remember(id);
        }
    }

    fn restore_settings(&self) {
        self.apply_settings(adjust::Settings::defaults());
        self.host.toast("Speedometer settings are back to the defaults.", 6_000);
    }

    fn restore_cruise_controls(&self) {
        match adjust::restore_cruise_hotkeys(Path::new(self.host.data_dir())) {
             Ok(()) => self.host.toast("Cruise controls return to the defaults the next time the game starts.", 6_000),
             Err(why) => {
                 self.host.log(LogLevel::Warn, &format!("can't restore the cruise controls: {why}"));
                 self.host.toast("Couldn't restore the cruise controls.", 6_000);
             }
        }
    }

    fn take_nav(&self, nav: adjust::Nav) {
        match nav {
             adjust::Nav::Close => {
                 self.menu_dismissed.store(true, Ordering::Relaxed);
                 self.close_sheet();
             }
             adjust::Nav::RestoreCruise => self.restore_cruise_controls(),
             adjust::Nav::RestoreSettings => self.restore_settings(),
             adjust::Nav::Stay => {}
        }
    }

    fn edit_settings(&self, edit: impl FnOnce(&mut adjust::Settings)) {
        let mut settings = *self.settings.lock().unwrap();
        edit(&mut settings);
        self.apply_settings(settings);
    }

    fn save_settings(&self) {
        let settings = *self.settings.lock().unwrap();
        if let Err(why) = settings.save(Path::new(self.host.data_dir())) {
             self.host.log(LogLevel::Warn, &format!("can't save the speedometer settings: {why}"));
        }
    }

    fn open_menu(&self) {
        self.menu_dismissed.store(false, Ordering::Relaxed);
        let mut settings = self.settings.lock().unwrap();
        settings.show = self.on.load(Ordering::Relaxed);
        settings.tempomat = self.tempomat.load(Ordering::Relaxed);
        drop(settings);
        self.page.lock().unwrap().show();
        self.host.input().focus(true);
    }

    fn close_sheet(&self) {
        let mut page = self.page.lock().unwrap();
        if page.open {
             page.hide();
             self.host.input().focus(false);
        }
    }

    fn sheet_open(&self) -> bool {
        self.page.lock().unwrap().open
    }

    fn sheet_input(&self) {
        if !self.menu_preview() {
             self.menu_dismissed.store(false, Ordering::Relaxed);
             self.close_sheet();
             return;
        }
        if self.settings.lock().unwrap().compatible {
             self.close_sheet();
             return;
        }
        if !self.sheet_open() {
             if self.menu_dismissed.load(Ordering::Relaxed) {
                 return;
             }
             self.open_menu();
        }
        let input = self.host.input();
        input.block_title(inp::BLOCK_KEYBOARD | inp::BLOCK_ALL_PAD | inp::BLOCK_MOUSE);
        let pads: Vec<inp::Pad> = (0..4).filter_map(|slot| input.pad_state(slot)).collect();
        let mut page = self.page.lock().unwrap();
        let mut settings = *self.settings.lock().unwrap();
        settings.show = self.on.load(Ordering::Relaxed);
        let before = settings;
        let nav = page.pad(&pads, &mut settings);
        let nav = if matches!(nav, adjust::Nav::Stay) {
             let held = input.is_key_down(inp::VK_DELETE)
                 || input.is_key_down(inp::VK_Y)
                 || pads.iter().any(|pad| pad.buttons & inp::PAD_Y != 0);
             page.restore_hold(held)
        } else {
             nav
        };
        drop(page);
        if settings != before {
             self.apply_settings(settings);
        }
        self.take_nav(nav);
    }
}

impl NativeMod for Speedo {
    const HAS_OVERLAY: bool = true;
    const HAS_KEY_LISTENER: bool = true;
    const HAS_GAMEPAD_LISTENER: bool = true;
    const HAS_MOUSE_LISTENER: bool = true;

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
        let settings = adjust::Settings::load(data);
        let layout = settings.layout;
        Ok(Self {
             host,
             on: AtomicBool::new(settings.show),
             kmh: AtomicBool::new(settings.kmh),
             show: OnceLock::new(),
             menu_mode: OnceLock::new(),
             corner: AtomicBool::new(settings.corner),
             corner_speed: AtomicBool::new(settings.corner_speed),
             compass: AtomicU32::new(settings.compass),
             at_edge: AtomicBool::new(settings.at_edge),
             digital_size: AtomicU32::new(layout.digital_size),
             show_name: AtomicBool::new(settings.show_name),
             show_model: AtomicBool::new(settings.show_model),
             show_gear: AtomicBool::new(settings.show_gear),
             name_spot: AtomicU32::new(settings.name_spot),
             model_spot: AtomicU32::new(settings.model_spot),
             gear_spot: AtomicU32::new(settings.gear_spot),
             cruise_spot: AtomicU32::new(settings.cruise_spot),
             name_slot: AtomicU32::new(settings.name_slot),
             model_slot: AtomicU32::new(settings.model_slot),
             gear_slot: AtomicU32::new(settings.gear_slot),
             cruise_slot: AtomicU32::new(settings.cruise_slot),
             speed_slot: AtomicU32::new(settings.speed_slot),
             hud_panel: AtomicBool::new(settings.hud_panel),
             hud_ring: AtomicBool::new(settings.hud_ring),
             hud_wrap: AtomicBool::new(settings.hud_wrap),
             name_size: AtomicU32::new(layout.name_size),
             model_size: AtomicU32::new(layout.model_size),
             gear_size: AtomicU32::new(layout.gear_size),
             cruise_size: AtomicU32::new(layout.cruise_size),
             name_ox: AtomicI32::new(layout.name_ox),
             name_oy: AtomicI32::new(layout.name_oy),
             model_ox: AtomicI32::new(layout.model_ox),
             model_oy: AtomicI32::new(layout.model_oy),
             gear_ox: AtomicI32::new(layout.gear_ox),
             gear_oy: AtomicI32::new(layout.gear_oy),
             cruise_ox: AtomicI32::new(layout.cruise_ox),
             cruise_oy: AtomicI32::new(layout.cruise_oy),
             tempomat: AtomicBool::new(settings.tempomat),
             easy_cruise: AtomicBool::new(settings.easy_cruise),
             tempomat_id: OnceLock::new(),
             cruise_step: AtomicU32::new(settings.cruise_step),
             cruise_toggle: AtomicBool::new(false),
             cruise_nudge: AtomicI32::new(0),
             cruise_cmd: AtomicU32::new(0),
             pad_drive: AtomicBool::new(false),
             pad_tap: Mutex::new([PadTap::default(); 4]),
             drive_throttle: AtomicU32::new(0),
             drive_brake: AtomicU32::new(0),
             key_w: AtomicBool::new(false),
             key_s: AtomicBool::new(false),
             pwm_w: Mutex::new(0.0),
             pwm_s: Mutex::new(0.0),
             hold: Mutex::new(Hold { on: false, target_ms: 0.0, saved_ms: 0.0, saved_veh: [0, 0], pedals: cruise::Pedals::default(), veh: [0, 0], last_log: None, watch: cruise::Watch::default() }),
             shown: Mutex::new(Shown::default()),
             last_reason: AtomicU32::new(u32::MAX),
             demo,
             demo_speed: Mutex::new(None),
             setting_ids: Mutex::new(Vec::new()),
             settings: Mutex::new(settings),
             page: Mutex::new(adjust::Page::new()),
             menu_dismissed: AtomicBool::new(false),
             old_one_runs,
             since: OnceLock::new(),
             told: AtomicU32::new(0),
        })
    }

    fn register(&self, host: Host) -> Result<(), String> {
        let user = std::ptr::from_ref(self) as usize;
        let cfg = host.config();
        if let Some(id) = cfg.register_bool("show", "Show speedometer", "Your speed while you drive. Settings opens the rest of the options for the current setup.", true, Some(on_show), user) {
             self.remember(id);
            let _ = self.show.set(id);
             let on = cfg.get_bool(id);
             self.on.store(on, Ordering::Relaxed);
             let mut settings = self.settings.lock().unwrap();
             if settings.show != on {
                 settings.show = on;
                 let _ = settings.save(Path::new(self.host.data_dir()));
             }
        }
        let compatible = self.settings.lock().unwrap().compatible;
        if let Some(id) = cfg.register_choice("settings_menu", "Settings menu", "Dynamic shows only the settings for the current setup. Compatible puts every setting on this page. A change applies the next time the game starts.", &["Dynamic", "Compatible"], u32::from(compatible), Some(on_menu_mode), user) {
             self.remember(id);
             let _ = self.menu_mode.set(id);
             let compatible = cfg.get_choice(id) == 1;
             let mut settings = self.settings.lock().unwrap();
             if settings.compatible != compatible {
                 settings.compatible = compatible;
                 let _ = settings.save(Path::new(self.host.data_dir()));
             }
        }
        if self.settings.lock().unwrap().compatible {
             self.register_compatible(user);
        } else if let Some(id) = cfg.register_button("settings", "Settings", "Opens the speedometer settings for the current setup. Up and down move. Enter or A turns an on or off setting. Left and right change the other rows. Hold Y or Delete to put these settings back to the defaults. Esc closes.", on_settings, user) {
             self.remember(id);
        }
        self.write_cruise_link();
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
        if host
             .actions()
             .action("tempomat", "Cruise Control / Tempomat")
             .description("Sets the current speed, takes the saved speed again, or turns cruise control off.")
             .default_key(KeyChord::new(inp::VK_END, 0))
             .on_trigger(on_tempomat_key, user)
             .is_none()
        {
             host.log(LogLevel::Warn, "couldn't register the Cruise Control / Tempomat hotkey");
        }
        if host
             .actions()
             .action("cruise-faster", "Cruise control faster")
             .description("Raises the set speed by the cruise speed step while cruise control is holding.")
             .default_key(KeyChord::new(inp::VK_PRIOR, 0))
             .on_trigger(on_cruise_faster, user)
             .is_none()
        {
             host.log(LogLevel::Warn, "couldn't register the cruise control faster hotkey");
        }
        if host
             .actions()
             .action("cruise-slower", "Cruise control slower")
             .description("Lowers the set speed by the cruise speed step while cruise control is holding.")
             .default_key(KeyChord::new(inp::VK_NEXT, 0))
             .on_trigger(on_cruise_slower, user)
             .is_none()
        {
             host.log(LogLevel::Warn, "couldn't register the cruise control slower hotkey");
        }
        if !host.natives().exists(PLAYER_PED_ID) {
             host.log(LogLevel::Warn, "this isn't title build 1.0.2.1: there's no speed to show");
        }
        Ok(())
    }

    fn tick(&self, frame: u32, dt: f64, player_ready: bool) {
        self.sheet_input();
        self.take_cruise_request();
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
        if demo.is_some() {
             self.drop_hold("demo");
        } else {
             self.tick_hold(dt, player_ready);
        }
        let preview = self.menu_preview() && self.on.load(Ordering::Relaxed) && !self.old_one_runs;
        let res = if preview {
             Ok(self.preview_drive())
        } else {
             match (player_ready, demo) {
                 (false, _) => Err(9),
                 (true, Some(mph)) if self.on.load(Ordering::Relaxed) && !self.paused() => {
                     let (name, model, gear) = self.extras_for(None, true);
                     Ok(Drive { speed_ms: mph / dial::MPH.per_ms, name, model, gear })
                 }
                 (true, _) => self.sample(),
             }
        };
        let reason = if preview { 10 } else { match res { Ok(_) => 0, Err(r) => r } };
        if self.last_reason.swap(reason, Ordering::Relaxed) != reason {
             let why = ["shown", "turned off", "pause menu", "no player", "on foot", "no vehicle", "first-person car view", "screen faded", "cutscene/switch", "not in the world", "settings preview"];
             self.host.log(LogLevel::Info, &format!("speedometer: {}", why.get(reason as usize).unwrap_or(&"?")));
        }
        let mut st = self.shown.lock().unwrap();
        st.at = Some(Instant::now());
        st.preview = preview;
        match res {
             Ok(drive) => {
                 st.visible = true;
                 st.speed_ms = drive.speed_ms;
                 st.name = drive.name;
                 st.model = drive.model;
                 st.gear = drive.gear;
                 st.cruise = self.cruise_label();
             }
             Err(_) => {
                 st.visible = false;
                 st.name.clear();
                 st.model.clear();
                 st.gear.clear();
                 st.cruise = self.cruise_label();
             }
        }
    }

    fn overlay(&self, surface: &Overlay) {
        self.draw(surface);
        if self.sheet_open() {
             let page = self.page.lock().unwrap();
             let settings = *self.settings.lock().unwrap();
             page.draw(surface, &settings);
        }
    }

    fn on_key(&self, vk: u8, down: bool, _repeats: u16, _modifiers: u8) -> bool {
        if self.sheet_open() {
             if down {
                 let mut page = self.page.lock().unwrap();
                 let mut settings = *self.settings.lock().unwrap();
                 settings.show = self.on.load(Ordering::Relaxed);
                 let before = settings;
                 let nav = page.key(vk, &mut settings);
                 drop(page);
                 if settings != before {
                     self.apply_settings(settings);
                 }
                 self.take_nav(nav);
             }
             return true;
        }
        // J and K are the blinkers. While the Cruise Control setting has the D-pad, keep those keys from blinking too.
        (vk == inp::VK_J || vk == inp::VK_K)
             && cruise::pad_split_active(self.tempomat.load(Ordering::Relaxed), self.pad_drive.load(Ordering::Relaxed))
    }

    fn on_gamepad(&self, slot: u32, connected: bool, pad: &mut inp::Pad) -> u32 {
        if self.sheet_open() {
             pad.buttons = 0;
             pad.left_x = 0.0;
             pad.left_y = 0.0;
             pad.right_x = 0.0;
             pad.right_y = 0.0;
             return 0;
        }
        let slot = slot as usize;
        if !connected {
             if let Ok(mut taps) = self.pad_tap.lock()
                 && let Some(tap) = taps.get_mut(slot)
             {
                 *tap = PadTap::default();
             }
             return 0;
        }
        let throttle = Self::pedal_of(self.drive_throttle.load(Ordering::Relaxed));
        let brake = Self::pedal_of(self.drive_brake.load(Ordering::Relaxed));
        if throttle > pad.right_trigger {
             pad.right_trigger = throttle;
        }
        if brake > pad.left_trigger {
             pad.left_trigger = brake;
        }
        let active = cruise::pad_split_active(self.tempomat.load(Ordering::Relaxed), self.pad_drive.load(Ordering::Relaxed));
        let holding = self.hold.lock().is_ok_and(|hold| hold.on);
        let Ok(mut taps) = self.pad_tap.lock() else { return 0 };
        let Some(tap) = taps.get_mut(slot) else { return 0 };
        if !active {
             tap.prev = pad.buttons;
             tap.left = cruise::SideTap::default();
             tap.right = cruise::SideTap::default();
             return 0;
        }
        let now = Instant::now();
        let left = inp::PAD_DPAD_LEFT;
        let right = inp::PAD_DPAD_RIGHT;
        let raw = pad.buttons;
        let easy = self.easy_cruise.load(Ordering::Relaxed);
        // One press and a double press split cruise from the blinker. A hold is left
        // for the game, so the radio wheel and character wheel can still open.
        let (buttons, left_act) = cruise::pad_side(raw, tap.prev, left, now, &mut tap.left, easy);
        if left_act == cruise::SideAct::Cruise {
             self.apply_pad_cruise(cruise::pad_cruise_step(0, left, holding, left, right).0);
        }
        let (buttons, right_act) = cruise::pad_side(buttons, tap.prev, right, now, &mut tap.right, easy);
        if right_act == cruise::SideAct::Cruise {
             self.apply_pad_cruise(cruise::pad_cruise_step(0, right, holding, left, right).0);
        }
        pad.buttons = buttons;
        tap.prev = raw;
        0
    }

    fn on_mouse(&self, _buttons: u8, _dx: i32, _dy: i32, _wheel: i32) -> bool {
        self.sheet_open()
    }

    fn shutdown(&self) {
        self.release_drive();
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
    with(user, |m| {
        m.on.store(value, Ordering::Relaxed);
        m.settings.lock().unwrap().show = value;
        m.save_settings();
    });
}
unsafe extern "C" fn on_settings(user: usize, _id: ConfigId) {
    with(user, |m| m.open_menu());
}
unsafe extern "C" fn on_menu_mode(user: usize, _id: ConfigId, index: u32) {
    with(user, |m| {
        let compatible = index == 1;
        let mut settings = m.settings.lock().unwrap();
        if settings.compatible != compatible {
             settings.compatible = compatible;
             drop(settings);
             m.save_settings();
             m.host.toast("Settings menu changes the next time the game starts.", 6_000);
        }
    });
}
unsafe extern "C" fn on_units(user: usize, _id: ConfigId, index: u32) {
    with(user, |m| m.edit_settings(|s| s.kmh = index == 1));
}
unsafe extern "C" fn on_corner(user: usize, _id: ConfigId, value: bool) {
    with(user, |m| m.edit_settings(|s| s.corner = value));
}
unsafe extern "C" fn on_corner_speed(user: usize, _id: ConfigId, value: bool) {
    with(user, |m| m.edit_settings(|s| s.corner_speed = value));
}
unsafe extern "C" fn on_compass(user: usize, _id: ConfigId, index: u32) {
    with(user, |m| m.edit_settings(|s| s.compass = index.min(2)));
}
unsafe extern "C" fn on_digital_size(user: usize, _id: ConfigId, value: i64) {
    with(user, |m| m.edit_settings(|s| s.layout.digital_size = value.clamp(0, dial::SIZES.len() as i64 - 1) as u32));
}
unsafe extern "C" fn on_position(user: usize, _id: ConfigId, index: u32) {
    with(user, |m| m.edit_settings(|s| s.at_edge = index == 1));
}
unsafe extern "C" fn on_name(user: usize, _id: ConfigId, value: bool) {
    with(user, |m| m.edit_settings(|s| s.show_name = value));
}
unsafe extern "C" fn on_model(user: usize, _id: ConfigId, value: bool) {
    with(user, |m| m.edit_settings(|s| s.show_model = value));
}
unsafe extern "C" fn on_gear(user: usize, _id: ConfigId, value: bool) {
    with(user, |m| m.edit_settings(|s| s.show_gear = value));
}
unsafe extern "C" fn on_name_spot(user: usize, _id: ConfigId, index: u32) {
    with(user, |m| m.edit_settings(|s| s.name_spot = index.min(8)));
}
unsafe extern "C" fn on_model_spot(user: usize, _id: ConfigId, index: u32) {
    with(user, |m| m.edit_settings(|s| s.model_spot = index.min(8)));
}
unsafe extern "C" fn on_gear_spot(user: usize, _id: ConfigId, index: u32) {
    with(user, |m| m.edit_settings(|s| s.gear_spot = index.min(8)));
}
unsafe extern "C" fn on_cruise_spot(user: usize, _id: ConfigId, index: u32) {
    with(user, |m| m.edit_settings(|s| s.cruise_spot = index.min(8)));
}
unsafe extern "C" fn on_name_slot(user: usize, _id: ConfigId, index: u32) {
    with(user, |m| m.edit_settings(|s| s.name_slot = index.min(dial::SLOT_COUNT - 1)));
}
unsafe extern "C" fn on_model_slot(user: usize, _id: ConfigId, index: u32) {
    with(user, |m| m.edit_settings(|s| s.model_slot = index.min(dial::SLOT_COUNT - 1)));
}
unsafe extern "C" fn on_gear_slot(user: usize, _id: ConfigId, index: u32) {
    with(user, |m| m.edit_settings(|s| s.gear_slot = index.min(dial::SLOT_COUNT - 1)));
}
unsafe extern "C" fn on_cruise_slot(user: usize, _id: ConfigId, index: u32) {
    with(user, |m| m.edit_settings(|s| s.cruise_slot = index.min(dial::SLOT_COUNT - 1)));
}
unsafe extern "C" fn on_speed_slot(user: usize, _id: ConfigId, index: u32) {
    with(user, |m| m.edit_settings(|s| s.speed_slot = index.min(dial::SLOT_COUNT - 1)));
}
unsafe extern "C" fn on_name_size(user: usize, _id: ConfigId, value: i64) {
    with(user, |m| m.edit_settings(|s| s.layout.name_size = value.clamp(10, 32) as u32));
}
unsafe extern "C" fn on_model_size(user: usize, _id: ConfigId, value: i64) {
    with(user, |m| m.edit_settings(|s| s.layout.model_size = value.clamp(10, 32) as u32));
}
unsafe extern "C" fn on_gear_size(user: usize, _id: ConfigId, value: i64) {
    with(user, |m| m.edit_settings(|s| s.layout.gear_size = value.clamp(10, 32) as u32));
}
unsafe extern "C" fn on_cruise_size(user: usize, _id: ConfigId, value: i64) {
    with(user, |m| m.edit_settings(|s| s.layout.cruise_size = value.clamp(10, 32) as u32));
}
unsafe extern "C" fn on_name_ox(user: usize, _id: ConfigId, value: i64) {
    with(user, |m| m.edit_settings(|s| s.layout.name_ox = value.clamp(dial::OFFSET_MIN, dial::OFFSET_MAX) as i32));
}
unsafe extern "C" fn on_name_oy(user: usize, _id: ConfigId, value: i64) {
    with(user, |m| m.edit_settings(|s| s.layout.name_oy = value.clamp(dial::OFFSET_MIN, dial::OFFSET_MAX) as i32));
}
unsafe extern "C" fn on_model_ox(user: usize, _id: ConfigId, value: i64) {
    with(user, |m| m.edit_settings(|s| s.layout.model_ox = value.clamp(dial::OFFSET_MIN, dial::OFFSET_MAX) as i32));
}
unsafe extern "C" fn on_model_oy(user: usize, _id: ConfigId, value: i64) {
    with(user, |m| m.edit_settings(|s| s.layout.model_oy = value.clamp(dial::OFFSET_MIN, dial::OFFSET_MAX) as i32));
}
unsafe extern "C" fn on_gear_ox(user: usize, _id: ConfigId, value: i64) {
    with(user, |m| m.edit_settings(|s| s.layout.gear_ox = value.clamp(dial::OFFSET_MIN, dial::OFFSET_MAX) as i32));
}
unsafe extern "C" fn on_gear_oy(user: usize, _id: ConfigId, value: i64) {
    with(user, |m| m.edit_settings(|s| s.layout.gear_oy = value.clamp(dial::OFFSET_MIN, dial::OFFSET_MAX) as i32));
}
unsafe extern "C" fn on_cruise_ox(user: usize, _id: ConfigId, value: i64) {
    with(user, |m| m.edit_settings(|s| s.layout.cruise_ox = value.clamp(dial::OFFSET_MIN, dial::OFFSET_MAX) as i32));
}
unsafe extern "C" fn on_cruise_oy(user: usize, _id: ConfigId, value: i64) {
    with(user, |m| m.edit_settings(|s| s.layout.cruise_oy = value.clamp(dial::OFFSET_MIN, dial::OFFSET_MAX) as i32));
}
unsafe extern "C" fn on_hud_panel(user: usize, _id: ConfigId, index: u32) {
    with(user, |m| m.edit_settings(|s| s.hud_panel = index == 1));
}
unsafe extern "C" fn on_hud_ring(user: usize, _id: ConfigId, index: u32) {
    with(user, |m| m.edit_settings(|s| s.hud_ring = index == 1));
}
unsafe extern "C" fn on_hud_wrap(user: usize, _id: ConfigId, index: u32) {
    with(user, |m| m.edit_settings(|s| s.hud_wrap = index == 1));
}
unsafe extern "C" fn on_tempomat(user: usize, _id: ConfigId, value: bool) {
    with(user, |m| m.edit_settings(|s| s.tempomat = value));
}
unsafe extern "C" fn on_easy_cruise(user: usize, _id: ConfigId, value: bool) {
    with(user, |m| m.edit_settings(|s| s.easy_cruise = value));
}
unsafe extern "C" fn on_cruise_step(user: usize, _id: ConfigId, value: i64) {
    with(user, |m| m.edit_settings(|s| s.cruise_step = value.clamp(1, 20) as u32));
}
unsafe extern "C" fn on_cruise_defaults(user: usize, _id: ConfigId) {
    with(user, |m| m.restore_cruise_controls());
}
unsafe extern "C" fn on_tempomat_key(user: usize, _id: ActionId) {
    with(user, |m| m.cruise_toggle.store(true, Ordering::Relaxed));
}
unsafe extern "C" fn on_cruise_faster(user: usize, _id: ActionId) {
    with(user, |m| {
        m.cruise_nudge.fetch_add(1, Ordering::Relaxed);
    });
}
unsafe extern "C" fn on_cruise_slower(user: usize, _id: ActionId) {
    with(user, |m| {
        m.cruise_nudge.fetch_sub(1, Ordering::Relaxed);
    });
}
unsafe extern "C" fn on_toggle(user: usize, _id: ActionId) {
    with(user, |m| {
        let now = !m.on.fetch_xor(true, Ordering::Relaxed);
        // The menu then says the same, and it stays that way after a restart.
        if let Some(id) = m.show.get() {
             m.host.config().set_bool(*id, now);
        }
        m.settings.lock().unwrap().show = now;
        m.save_settings();
        m.host.log(LogLevel::Info, if now { "speedometer on (hotkey)" } else { "speedometer off (hotkey)" });
    });
}

declare_mod!(Speedo);
