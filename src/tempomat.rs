//! Cruise control in the game: what the keys, the D-pad and Vehicle Controls ask for, and holding the
//! speed frame by frame. The sums (pedals, crash check, D-pad presses) are in `cruise.rs`.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};

use pengvin_mod::LogLevel;
use pengvin_mod::input as inp;

use crate::cruise::{self, PadCruise, PadMode, Pedals, SideAct, SideTap, Watch};
use crate::{GET_ENTITY_SPEED, GET_VEHICLE_PED_IS_USING, IS_PED_IN_ANY_VEHICLE, PLAYER_PED_ID, Speedo, dial, gear};

/// J and K count as the D-pad's own for this long after a press (some controller layouts send both).
const DPAD_ECHO: Duration = Duration::from_millis(500);

const SET: u32 = 1;
const RESUME: u32 = 2;
const TOGGLE: u32 = 3;

#[derive(Clone, Copy, Default)]
struct PadTap {
    prev: u32,
    left: SideTap,
    right: SideTap,
}

#[derive(Default)]
struct Hold {
    on: bool,
    target_ms: f32,
    /// Set speed kept after a brake or the hotkey, until the player leaves the car.
    saved_ms: f32,
    veh: [u64; 2],
    pedals: Pedals,
    last_log: Option<Instant>,
    watch: Watch,
}

/// Where the player is, looked up once per tick.
enum Cab {
    /// Not at the wheel of a car or motorcycle; why, in the words of `cruise::forgets_saved_speed`.
    Out(&'static str),
    Driving {
        veh: [u64; 2],
        speed: f32,
    },
}

/// The atomics are shared with the threads that keys and pads arrive on.
#[derive(Default)]
pub struct Tempomat {
    /// SET, RESUME or TOGGLE.
    cmd: AtomicU32,
    /// Steps to add to the set speed. Positive raises it, negative lowers it.
    nudge: AtomicI32,
    /// The setting is on and the player is driving, so the D-pad is ours.
    dpad_ours: AtomicBool,
    pad_tap: Mutex<[PadTap; 4]>,
    dpad_at: Mutex<Option<Instant>>,
    holding: AtomicBool,
    /// The player last used a controller: then the triggers drive, else W and S.
    on_pad: AtomicBool,
    /// Pedals wanted this frame, as f32 bits.
    throttle: AtomicU32,
    brake: AtomicU32,
    key_w: AtomicBool,
    key_s: AtomicBool,
    /// Where W and S are in their on/off cycle.
    phase: Mutex<(f32, f32)>,
    hold: Mutex<Hold>,
    /// For tests: the file `cruise-log` was there at the start, so every tenth of a second is logged.
    chatty: bool,
}

fn pedal(bits: &AtomicU32) -> f32 {
    f32::from_bits(bits.load(Relaxed))
}

impl Tempomat {
    pub fn new(chatty: bool) -> Self {
        Self { chatty, ..Self::default() }
    }

    pub fn toggle(&self) {
        self.cmd.store(TOGGLE, Relaxed);
    }

    pub fn step(&self, by: i32) {
        self.nudge.fetch_add(by, Relaxed);
    }

    fn press(&self, action: PadCruise) {
        match action {
            PadCruise::Slower => self.step(-1),
            PadCruise::Faster => self.step(1),
            PadCruise::SetCurrent => self.cmd.store(SET, Relaxed),
            PadCruise::Resume => self.cmd.store(RESUME, Relaxed),
        }
    }
}

impl Speedo {
    fn cab(&self) -> Cab {
        let Some(ped) = self.call2(PLAYER_PED_ID, &[]) else { return Cab::Out("no player") };
        if !self.flag(IS_PED_IN_ANY_VEHICLE, &[ped[0], ped[1], 0, 0, 0]) {
            return Cab::Out("on foot");
        }
        let Some(veh) = self.call2(GET_VEHICLE_PED_IS_USING, &[ped[0], ped[1], 0]).filter(|v| *v != [0, 0]) else {
            return Cab::Out("no vehicle");
        };
        if !cruise::driving(self.host, ped, veh) {
            return Cab::Out("left the car");
        }
        let speed = self.call1(GET_ENTITY_SPEED, &veh).map_or(0.0, |r| f32::from_bits(r as u32));
        Cab::Driving { veh, speed: if speed.is_finite() { speed.abs() } else { 0.0 } }
    }

    /// The line on the screen, and whether cruise is holding right now.
    pub fn cruise_label(&self) -> (String, bool) {
        let hold = self.cruise.hold.lock().unwrap();
        let speed = if hold.on { hold.target_ms } else { hold.saved_ms };
        if speed < cruise::MIN_MS {
            return (String::new(), hold.on);
        }
        let u = dial::units(self.set().kmh);
        (format!("Cruise {:.0} {}", speed * u.per_ms, u.name), hold.on)
    }

    pub fn drop_hold(&self, why: &str) {
        let mut hold = self.cruise.hold.lock().unwrap();
        let was = hold.on;
        hold.on = false;
        let forgot = cruise::forgets_saved_speed(why) && hold.saved_ms > 0.0;
        if forgot {
            *hold = Hold::default();
        }
        drop(hold);
        if was {
            self.host.log(LogLevel::Info, &format!("tempomat off ({why})"));
        }
        if forgot {
            self.host.log(LogLevel::Info, &format!("tempomat cleared ({why})"));
        }
        self.cruise.holding.store(false, Relaxed);
        self.release_drive();
    }

    fn hold_key(&self, vk: u8, flag: &AtomicBool, down: bool) {
        if flag.load(Relaxed) != down && self.host.input_ext().inject_key(vk, down) {
            flag.store(down, Relaxed);
        }
    }

    pub fn release_drive(&self) {
        let c = &self.cruise;
        c.throttle.store(0, Relaxed);
        c.brake.store(0, Relaxed);
        self.hold_key(inp::VK_W, &c.key_w, false);
        self.hold_key(inp::VK_S, &c.key_s, false);
        *c.phase.lock().unwrap() = (0.0, 0.0);
    }

    /// The player's own throttle and brake. Injected keys are not in `is_key_down`, so W and S here are the player's.
    fn player(&self) -> Pedals {
        let c = &self.cruise;
        let input = self.host.input();
        let (mut throttle, mut brake) = (0.0_f32, 0.0_f32);
        for pad in (0..4).filter_map(|slot| input.pad_state(slot)) {
            throttle = throttle.max(pad.right_trigger);
            brake = brake.max(pad.left_trigger);
        }
        if input.is_key_down(inp::VK_W) {
            throttle = 1.0;
        }
        if input.is_key_down(inp::VK_S) || input.is_key_down(inp::VK_SPACE) {
            brake = 1.0;
        }
        // Other keys the player may have chosen show up in the title's controls. Those also rise with
        // our own pedals, so they only count while we don't press that one.
        let seen = cruise::player_pedals(self.host);
        if pedal(&c.throttle) <= 0.02 && !c.key_w.load(Relaxed) {
            throttle = throttle.max(seen.throttle);
        }
        if pedal(&c.brake) <= 0.02 && !c.key_s.load(Relaxed) {
            brake = brake.max(seen.brake);
        }
        Pedals { throttle: if throttle < 0.08 { 0.0 } else { throttle }, brake, ..Pedals::default() }
    }

    fn apply_drive(&self, pedals: Pedals, player: Pedals, dt: f32) {
        let c = &self.cruise;
        let throttle = if player.throttle > pedals.throttle { 0.0 } else { pedals.throttle };
        c.throttle.store(throttle.to_bits(), Relaxed);
        c.brake.store(pedals.brake.to_bits(), Relaxed);
        // Keys are on or off, so a part of the pedal is that part of a short cycle. A trigger is exact.
        let keys = !c.on_pad.load(Relaxed);
        let mut phase = c.phase.lock().unwrap();
        let w = keys && cruise::pwm_on(throttle, &mut phase.0, dt) && !self.host.input().is_key_down(inp::VK_W);
        let s = keys && cruise::pwm_on(pedals.brake, &mut phase.1, dt);
        drop(phase);
        self.hold_key(inp::VK_W, &c.key_w, w);
        self.hold_key(inp::VK_S, &c.key_s, s);
        cruise::hold(self.host, Pedals { throttle, ..pedals }, player);
    }

    /// Start holding: the saved speed if `resume` and there is one, else the speed the car has.
    fn engage(&self, veh: [u64; 2], speed: f32, resume: bool) {
        if !cruise::natives_ready(self.host) || gear::label(self.host).as_deref() == Some("R") {
            return;
        }
        let mut hold = self.cruise.hold.lock().unwrap();
        let saved = if resume && hold.veh == veh { hold.saved_ms } else { 0.0 };
        let Some(target) = cruise::engage_target(saved, speed) else {
            drop(hold);
            let u = dial::units(self.set().kmh);
            self.host.toast(&format!("Cruise control works from {:.0} {}.", (cruise::MIN_MS * u.per_ms).ceil(), u.name), 2_500);
            return;
        };
        *hold = Hold {
            on: true,
            target_ms: target,
            saved_ms: target,
            veh,
            pedals: Pedals::take_over(speed, target),
            last_log: None,
            watch: Watch::start(speed),
        };
        drop(hold);
        self.cruise.holding.store(true, Relaxed);
        self.host.log(LogLevel::Info, &format!("tempomat on {target:.1} m/s"));
    }

    /// Faster or slower. While nothing is held this only moves the speed that is taken next.
    fn nudge_speed(&self, veh: [u64; 2], speed: f32, steps: i32) {
        let set = self.set();
        let step = cruise::step_ms(set.cruise_step, set.kmh);
        let mut hold = self.cruise.hold.lock().unwrap();
        if hold.veh != veh {
            *hold = Hold { veh, ..Hold::default() };
        }
        hold.saved_ms = cruise::nudged(hold.saved_ms, speed, steps, step);
        hold.target_ms = hold.saved_ms;
    }

    pub fn tick_hold(&self, dt: f32, player_ready: bool) {
        let c = &self.cruise;
        let cmd = c.cmd.swap(0, Relaxed);
        let nudge = c.nudge.swap(0, Relaxed);
        if !self.set().tempomat {
            if c.dpad_ours.swap(false, Relaxed) || c.holding.load(Relaxed) || c.hold.lock().unwrap().saved_ms > 0.0 {
                self.drop_hold("turned off");
            }
            return;
        }
        if !player_ready || self.paused() {
            c.dpad_ours.store(false, Relaxed);
            if c.holding.load(Relaxed) {
                self.drop_hold("pause menu");
            }
            return;
        }
        let (veh, speed) = match self.cab() {
            Cab::Driving { veh, speed } => (veh, speed),
            Cab::Out(why) => {
                c.dpad_ours.store(false, Relaxed);
                if c.hold.lock().unwrap().saved_ms > 0.0 {
                    self.drop_hold(why);
                }
                return;
            }
        };
        c.dpad_ours.store(true, Relaxed);
        if c.hold.lock().unwrap().veh != veh {
            self.drop_hold("left the car");
        }
        let holding = c.holding.load(Relaxed);
        match cmd {
            TOGGLE if holding => self.drop_hold("hotkey"),
            TOGGLE | RESUME if !holding => self.engage(veh, speed, true),
            SET if !holding => self.engage(veh, speed, false),
            _ => {}
        }
        if nudge != 0 {
            self.nudge_speed(veh, speed, nudge);
        }
        if c.holding.load(Relaxed) {
            self.keep_speed(speed, dt);
        }
    }

    fn keep_speed(&self, speed: f32, dt: f32) {
        let player = self.player();
        if player.brake >= cruise::BRAKE_CANCEL {
            return self.drop_hold("brake");
        }
        if gear::label(self.host).as_deref() == Some("R") {
            return self.drop_hold("reverse");
        }
        let mut hold = self.cruise.hold.lock().unwrap();
        let (target, throttle) = (hold.target_ms, hold.pedals.throttle);
        if let Some(why) = cruise::watch_step(&mut hold.watch, speed, target, throttle, dt) {
            drop(hold);
            return self.drop_hold(why);
        }
        hold.pedals = if player.throttle > throttle && speed > target {
            // The player drives faster for a moment: take over cleanly afterwards.
            Pedals::take_over(speed, target)
        } else {
            cruise::approach(speed, target, dt, hold.pedals)
        };
        let pedals = hold.pedals;
        let every = Duration::from_millis(if self.cruise.chatty { 100 } else { 10_000 });
        let due = hold.last_log.is_none_or(|t| t.elapsed() >= every);
        if due {
            hold.last_log = Some(Instant::now());
        }
        drop(hold);
        if due {
            self.host.log(
                LogLevel::Info,
                &format!(
                    "tempomat hold {speed:.2} / {target:.2} m/s throttle {:.2} brake {:.2} trim {:.2}",
                    pedals.throttle, pedals.brake, pedals.trim
                ),
            );
        }
        self.apply_drive(pedals, player, dt);
    }

    fn data(&self, name: &str) -> PathBuf {
        Path::new(self.host.data_dir()).join(name)
    }

    pub fn write_cruise_link(&self) {
        let _ = std::fs::write(self.data("cruise-link"), format!("enabled={}\n", u8::from(self.set().tempomat)));
    }

    /// Vehicle Controls asks for a flip by writing `cruise-toggle`, or a value by writing `cruise-set`.
    pub fn take_cruise_request(&self) {
        let is = self.set().tempomat;
        let mut want = None;
        if std::fs::remove_file(self.data("cruise-toggle")).is_ok() {
            want = Some(!is);
        }
        let set = self.data("cruise-set");
        if let Ok(text) = std::fs::read_to_string(&set) {
            let _ = std::fs::remove_file(&set);
            want = Some(matches!(text.trim().to_ascii_lowercase().as_str(), "1" | "true" | "on"));
        }
        match want {
            Some(want) if want != is => {
                self.edit_settings(|s| s.tempomat = want);
                self.show_in_config("tempomat");
                self.host
                    .log(LogLevel::Info, if want { "tempomat on (vehicle controls)" } else { "tempomat off (vehicle controls)" });
            }
            Some(_) => self.write_cruise_link(),
            None => {}
        }
    }

    /// A key of the player. True keeps it from the game: J and K, if they only repeat a D-pad press.
    pub fn cruise_key(&self, vk: u8, down: bool) -> bool {
        let c = &self.cruise;
        let ours = (vk == inp::VK_W && c.key_w.load(Relaxed)) || (vk == inp::VK_S && c.key_s.load(Relaxed));
        if down && !ours {
            c.on_pad.store(false, Relaxed);
        }
        (vk == inp::VK_J || vk == inp::VK_K)
            && c.dpad_ours.load(Relaxed)
            && c.dpad_at.lock().unwrap().is_some_and(|t| t.elapsed() < DPAD_ECHO)
    }

    pub fn cruise_pad(&self, slot: usize, connected: bool, pad: &mut inp::Pad) {
        const LEFT: u32 = inp::PAD_DPAD_LEFT;
        const RIGHT: u32 = inp::PAD_DPAD_RIGHT;
        let c = &self.cruise;
        let mut taps = c.pad_tap.lock().unwrap();
        let Some(tap) = taps.get_mut(slot) else { return };
        if !connected {
            *tap = PadTap::default();
            return;
        }
        let moved = [pad.left_x, pad.left_y, pad.right_x, pad.right_y].iter().any(|v| v.abs() > 0.3);
        if pad.buttons != 0 || moved || pad.left_trigger.max(pad.right_trigger) > 0.1 {
            c.on_pad.store(true, Relaxed);
        }
        if c.on_pad.load(Relaxed) {
            pad.right_trigger = pad.right_trigger.max(pedal(&c.throttle));
            pad.left_trigger = pad.left_trigger.max(pedal(&c.brake));
        }
        let raw = pad.buttons;
        if !c.dpad_ours.load(Relaxed) {
            *tap = PadTap { prev: raw, ..PadTap::default() };
            return;
        }
        let now = Instant::now();
        if raw & (LEFT | RIGHT) != 0 {
            *c.dpad_at.lock().unwrap() = Some(now);
        }
        let mode = PadMode::from_choice(self.set().dpad);
        let holding = c.holding.load(Relaxed);
        for (bit, side) in [(LEFT, &mut tap.left), (RIGHT, &mut tap.right)] {
            let (seen, act) = cruise::pad_side(raw, tap.prev, bit, now, side, mode);
            pad.buttons = pad.buttons & !bit | seen & bit;
            if act == SideAct::Cruise {
                c.press(cruise::pad_cruise(bit == RIGHT, holding));
            }
        }
        tap.prev = raw;
    }
}
