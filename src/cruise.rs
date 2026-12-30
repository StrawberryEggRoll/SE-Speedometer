//! Tempomat: holds a set speed by easing the throttle up and the brake down.
//!
//! The pedal values move a little each frame, so the car speeds up and slows down
//! gradually instead of jumping to the set speed. The title still does the driving.
//! SET_CONTROL_VALUE_NEXT_FRAME is sent too, but on this PengVIn build the car
//! follows the held accelerate key and the pad trigger, so those are driven as well.

use std::time::{Duration, Instant};

use pengvin_mod::Host;

const GET_CONTROL_UNBOUND_NORMAL: u64 = 0x13AD_F63A_A47B_2F63;
const SET_CONTROL_VALUE_NEXT_FRAME: u64 = 0x045C_4FA1_175D_A798;
const GET_ENTITY_MODEL: u64 = 0x6DEF_2C9A_2589_560C;
const IS_THIS_MODEL_A_CAR: u64 = 0x5385_2E42_645E_00E9;
const IS_THIS_MODEL_A_BIKE: u64 = 0xDEDA_3388_8CCE_42E0;
const IS_THIS_MODEL_A_BICYCLE: u64 = 0xD7CA_5AE9_D45F_5198;
const GET_DRIVER_SEAT_INDEX: u64 = 0x6CAB_0930_19D8_AB2F;
const GET_PED_IN_VEHICLE_SEAT: u64 = 0x8F49_AC99_44BF_22DD;

/// joaat of the title's vehicle control names.
/// Cars read the CAR_ accelerate and brake actions; bikes still use the generic ones.
const INPUT_VEH_ACCELERATE: u64 = 0x5B9F_D4E2;
const INPUT_VEH_BRAKE: u64 = 0x6E1F_639B;
const INPUT_VEH_HANDBRAKE: u64 = 0x65D2_4C98;
const INPUT_VEH_CAR_ACCELERATE: u64 = 0xB9F5_44B0;
const INPUT_VEH_CAR_BRAKE: u64 = 0xD188_7B3F;

/// Lowest speed the tempomat will take, in m/s. About 13 mph.
pub const MIN_MS: f32 = 6.0;
/// Highest set speed, in m/s. The mph dial ends at 160.
pub const MAX_MS: f32 = 160.0 / 2.236_936;
const COAST_MS: f32 = 1.2;
const THROTTLE_RATE: f32 = 0.8;
const THROTTLE_OFF_RATE: f32 = 1.6;
const MAX_THROTTLE: f32 = 0.95;
/// Throttle for every m/s below the set speed, and throttle taken off for every m/s² the car already gains.
const PUSH: f32 = 0.14;
const EASE: f32 = 0.10;
/// Seconds the measured acceleration is smoothed over.
const ACCEL_SMOOTH: f32 = 0.15;
const BRAKE_RATE: f32 = 0.40;
const MAX_BRAKE: f32 = 0.38;
pub const BRAKE_CANCEL: f32 = 0.18;
/// Extra throttle added each second for every m/s the car stays under the set speed.
const TRIM_GAIN: f32 = 0.035;
const TRIM_MAX: f32 = 0.92;
/// The trim learns within this many m/s of the set speed.
const TRIM_NEAR: f32 = 1.2;
/// A drop this large in a short window is a crash, not ordinary slowing.
const IMPACT_DROP_MS: f32 = 5.0;
const IMPACT_WINDOW: f32 = 0.22;
/// One tick this sharp is already a crash, even before the window fills.
const IMPACT_TICK_MS: f32 = 3.5;
/// Speed this low, while the tempomat is still asking for throttle, means the car is stuck.
const STUCK_MS: f32 = 1.8;
const STUCK_SECS: f32 = 0.55;
const STUCK_THROTTLE: f32 = 0.35;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pedals {
    pub throttle: f32,
    pub brake: f32,
    /// Throttle kept while the car stays under the set speed. A partial pedal alone
    /// settles a few mph short, so this keeps rising until the set speed is back.
    pub trim: f32,
    /// The car's speed at the last step, and how fast it was gaining.
    pub speed: f32,
    pub accel: f32,
}

/// Recent speed, so a crash or a stuck car can let the tempomat go.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Watch {
    pub last_ms: f32,
    pub window_ms: f32,
    pub window_age: f32,
    pub stuck_for: f32,
}

impl Watch {
    pub fn start(speed: f32) -> Self {
        Self { last_ms: speed, window_ms: speed, window_age: 0.0, stuck_for: 0.0 }
    }
}

/// Leaving the car, or switching the cruise setting off, forgets the saved speed.
/// A brake, the hotkey, reverse, a crash, or getting stuck only lets go of the hold.
pub fn forgets_saved_speed(why: &str) -> bool {
    matches!(why, "on foot" | "left the car" | "no vehicle" | "no player" | "demo" | "turned off")
}

/// What a D-pad press does while the cruise setting is on and the player is driving.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadCruise {
    /// Left, while cruise is off: hold the current speed.
    SetCurrent,
    /// Right, while cruise is off: take the saved speed again, or the current speed if none is saved.
    Resume,
    Slower,
    Faster,
}

/// How the D-pad is shared between cruise control and the blinkers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadMode {
    /// One press blinks, a double press works cruise.
    Double,
    /// One press works cruise, a double press blinks.
    Single,
    /// Every press works cruise, at once. The D-pad never blinks.
    Direct,
}

impl PadMode {
    pub fn from_choice(i: u32) -> Self {
        match i {
            1 => Self::Single,
            2 => Self::Direct,
            _ => Self::Double,
        }
    }
}

/// A hold this long is left for the game, so the radio wheel or character wheel can open.
/// An ordinary press takes 80 to 200 ms.
pub const PAD_HOLD: Duration = Duration::from_millis(250);
/// A second press inside this window is a double press.
pub const PAD_DOUBLE: Duration = Duration::from_millis(320);
/// How long a blinker press is shown to the game.
pub const PAD_BLINK: Duration = Duration::from_millis(90);

/// One side of the D-pad, while cruise control is choosing between cruise and the blinker.
#[derive(Clone, Copy, Debug, Default)]
pub struct SideTap {
    pub down_at: Option<Instant>,
    pub held: bool,
    pub pending_at: Option<Instant>,
    pub second: bool,
    pub blink_until: Option<Instant>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SideAct {
    None,
    Cruise,
}

/// Hide one D-pad side from the game until it is known what the press is for (see [`PadMode`]).
/// A hold is passed through. The returned buttons are what the game should see.
pub fn pad_side(buttons: u32, prev: u32, bit: u32, now: Instant, tap: &mut SideTap, mode: PadMode) -> (u32, SideAct) {
    let down = buttons & bit != 0;
    let was = prev & bit != 0;
    let mut act = SideAct::None;
    let mut out = buttons & !bit;
    let single = mode == PadMode::Single;

    if let Some(start) = tap.pending_at
        && now.saturating_duration_since(start) >= PAD_DOUBLE
        && !down
    {
        tap.pending_at = None;
        if single {
            act = SideAct::Cruise;
        } else {
            tap.blink_until = Some(now + PAD_BLINK);
        }
    }

    if down {
        if !was {
            tap.second = tap.pending_at.take().is_some();
            tap.down_at = Some(now);
            tap.held = false;
        }
        if tap.down_at.is_some_and(|start| now.saturating_duration_since(start) >= PAD_HOLD) {
            tap.held = true;
            tap.second = false;
            out |= bit;
        }
    } else if was {
        if !tap.held && tap.down_at.is_some() {
            match (mode, tap.second) {
                (PadMode::Direct, _) | (PadMode::Double, true) => act = SideAct::Cruise,
                (PadMode::Single, true) => tap.blink_until = Some(now + PAD_BLINK),
                (_, false) => tap.pending_at = Some(now),
            }
        }
        tap.second = false;
        tap.down_at = None;
        tap.held = false;
    }

    if tap.blink_until.is_some_and(|until| now < until) {
        out |= bit;
    } else {
        tap.blink_until = None;
    }
    (out, act)
}

/// What a D-pad press means. `holding` is whether cruise is holding a speed right now.
pub fn pad_cruise(right: bool, holding: bool) -> PadCruise {
    match (right, holding) {
        (false, false) => PadCruise::SetCurrent,
        (true, false) => PadCruise::Resume,
        (false, true) => PadCruise::Slower,
        (true, true) => PadCruise::Faster,
    }
}

/// How far one faster or slower press moves the set speed, in m/s.
pub fn step_ms(units: u32, kmh: bool) -> f32 {
    let units = units.clamp(1, 20) as f32;
    if kmh { units / 3.6 } else { units / 2.236_936 }
}

/// Speed to hold when cruise is switched back on. A saved speed wins over the current speed.
/// `None` means the car is still too slow to take cruise.
pub fn engage_target(saved_ms: f32, current_ms: f32) -> Option<f32> {
    let current_ms = if current_ms.is_finite() { current_ms } else { 0.0 };
    if current_ms < MIN_MS {
        return None;
    }
    if saved_ms.is_finite() && saved_ms >= MIN_MS { Some(saved_ms.clamp(MIN_MS, MAX_MS)) } else { Some(current_ms.min(MAX_MS)) }
}

/// The set speed after `steps` presses of faster or slower. With no set speed yet it starts from the car's own.
pub fn nudged(saved_ms: f32, current_ms: f32, steps: i32, step: f32) -> f32 {
    let from = if saved_ms.is_finite() && saved_ms >= MIN_MS {
        saved_ms
    } else if current_ms.is_finite() {
        current_ms.max(MIN_MS)
    } else {
        MIN_MS
    };
    (from + steps as f32 * step).clamp(MIN_MS, MAX_MS)
}

/// Why the tempomat should let go after this tick, if it should.
pub fn watch_step(watch: &mut Watch, speed: f32, target: f32, throttle: f32, dt: f32) -> Option<&'static str> {
    let dt = if dt.is_finite() { dt.clamp(0.0, 0.1) } else { 0.0 };
    let speed = if speed.is_finite() { speed.max(0.0) } else { 0.0 };
    let tick_drop = watch.last_ms - speed;
    watch.window_age += dt;
    let window_drop = watch.window_ms - speed;
    if tick_drop >= IMPACT_TICK_MS || (watch.window_age >= IMPACT_WINDOW && window_drop >= IMPACT_DROP_MS) {
        watch.last_ms = speed;
        return Some("impact");
    }
    if watch.window_age >= IMPACT_WINDOW {
        watch.window_ms = speed;
        watch.window_age = 0.0;
    }
    if speed < STUCK_MS && target >= MIN_MS && throttle >= STUCK_THROTTLE {
        watch.stuck_for += dt;
        if watch.stuck_for >= STUCK_SECS {
            watch.last_ms = speed;
            return Some("stuck");
        }
    } else {
        watch.stuck_for = 0.0;
    }
    watch.last_ms = speed;
    None
}

/// About the throttle a car needs to keep this speed. The trim corrects it for the car and the hill.
fn feed(target: f32) -> f32 {
    (0.10 + target * 0.006).clamp(0.0, 0.5)
}

impl Pedals {
    /// Pedals to take over with: no gap in the throttle when cruise starts at the current speed.
    pub fn take_over(speed: f32, target: f32) -> Self {
        let trim = feed(target);
        Self { throttle: if speed <= target + COAST_MS { trim } else { 0.0 }, brake: 0.0, trim, speed, accel: 0.0 }
    }
}

/// Next pedal values that move `speed` toward `target` without jumping.
pub fn approach(speed: f32, target: f32, dt: f32, prev: Pedals) -> Pedals {
    let dt = if dt.is_finite() { dt.clamp(0.0, 0.1) } else { 0.0 };
    if dt <= 0.0 {
        return prev;
    }
    let err = target - speed;
    let accel = prev.accel + ((speed - prev.speed) / dt - prev.accel) * (dt / ACCEL_SMOOTH).min(1.0);
    let accel = if accel.is_finite() { accel.clamp(-30.0, 30.0) } else { 0.0 };
    let mut trim = if prev.trim.is_finite() { prev.trim.clamp(0.0, TRIM_MAX) } else { feed(target) };
    // Far from the set speed the push does the work. The trim only learns close to it, or when
    // the car has stopped gaining (a hill, a weak car), so it can't pile up and overshoot.
    if err.abs() < TRIM_NEAR || (err > 0.0 && accel < 0.3) {
        trim = (trim + err.clamp(-TRIM_NEAR, TRIM_NEAR) * TRIM_GAIN * dt).clamp(0.0, TRIM_MAX);
    }
    // too fast: off the throttle twice as firmly, so a lower set speed is felt at once
    let push = if err < 0.0 { 2.0 * PUSH } else { PUSH };
    let want_t = if err < -COAST_MS { 0.0 } else { (trim + err * push - accel * EASE).clamp(0.0, MAX_THROTTLE) };
    let want_b = if err < -COAST_MS { ((-err - COAST_MS) / 8.0).clamp(0.06, MAX_BRAKE) } else { 0.0 };
    let rate = if want_t < prev.throttle { THROTTLE_OFF_RATE } else { THROTTLE_RATE };
    let brake_rate = if want_b < prev.brake { 3.0 * BRAKE_RATE } else { BRAKE_RATE };
    Pedals {
        throttle: ramp(prev.throttle, want_t, rate * dt),
        brake: ramp(prev.brake, want_b, brake_rate * dt),
        trim,
        speed,
        accel,
    }
}

fn ramp(cur: f32, want: f32, max_delta: f32) -> f32 {
    let next = cur + (want - cur).clamp(-max_delta, max_delta);
    if next.is_finite() { next.clamp(0.0, 1.0) } else { 0.0 }
}

/// Keyboard accelerate is on or off, so a partial pedal is held for that share of a short cycle.
pub fn pwm_on(level: f32, phase: &mut f32, dt: f32) -> bool {
    let level = if level.is_finite() { level.clamp(0.0, 1.0) } else { 0.0 };
    if level <= 0.04 {
        *phase = 0.0;
        return false;
    }
    if level >= 0.97 {
        return true;
    }
    let dt = if dt.is_finite() { dt.clamp(0.0, 0.1) } else { 0.0 };
    *phase += dt / 0.12;
    if *phase >= 1.0 {
        *phase -= phase.floor();
    }
    *phase < level
}

fn call1(host: Host, hash: u64, args: &[u64]) -> Option<u64> {
    unsafe { host.natives().call::<1>(hash, args) }.map(|r| r[0])
}

fn call2(host: Host, hash: u64, args: &[u64]) -> Option<[u64; 2]> {
    unsafe { host.natives().call::<2>(hash, args) }
}

fn flag(host: Host, hash: u64, args: &[u64]) -> bool {
    call1(host, hash, args).is_some_and(|r| r & 0xff != 0)
}

fn control(host: Host, action: u64) -> f32 {
    call1(host, GET_CONTROL_UNBOUND_NORMAL, &[0, action])
        .map(|r| f32::from_bits(r as u32))
        .filter(|v| v.is_finite())
        .unwrap_or(0.0)
        .clamp(0.0, 1.0)
}

fn set_control(host: Host, action: u64, value: f32) {
    let args = [0, action, u64::from(value.clamp(0.0, 1.0).to_bits())];
    let _ = unsafe { host.natives().call::<1>(SET_CONTROL_VALUE_NEXT_FRAME, &args) };
}

fn set_throttle(host: Host, value: f32) {
    set_control(host, INPUT_VEH_CAR_ACCELERATE, value);
    set_control(host, INPUT_VEH_ACCELERATE, value);
}

fn set_brake(host: Host, value: f32) {
    set_control(host, INPUT_VEH_CAR_BRAKE, value);
    set_control(host, INPUT_VEH_BRAKE, value);
}

/// The player's own brake, handbrake, throttle.
pub fn player_pedals(host: Host) -> Pedals {
    let throttle = control(host, INPUT_VEH_CAR_ACCELERATE).max(control(host, INPUT_VEH_ACCELERATE));
    let brake = control(host, INPUT_VEH_CAR_BRAKE).max(control(host, INPUT_VEH_BRAKE)).max(control(host, INPUT_VEH_HANDBRAKE));
    Pedals { throttle, brake, ..Pedals::default() }
}

/// Cars and motorcycles can hold cruise. Bicycles cannot.
pub fn cruise_model(model: u64, is_car: bool, is_bike: bool, is_bicycle: bool) -> bool {
    if is_bicycle {
        return false;
    }
    if crate::vehicles::vehicle_by_key(model).is_some_and(|v| v.category == crate::vehicles::VehicleCategory::Bicycles) {
        return false;
    }
    is_car || is_bike
}

/// True when this ped is driving a car or a motorcycle.
pub fn driving(host: Host, ped: [u64; 2], veh: [u64; 2]) -> bool {
    let Some(model) = call1(host, GET_ENTITY_MODEL, &veh) else { return false };
    let is_car = flag(host, IS_THIS_MODEL_A_CAR, &[model]);
    let is_bike = flag(host, IS_THIS_MODEL_A_BIKE, &[model]);
    let is_bicycle = flag(host, IS_THIS_MODEL_A_BICYCLE, &[model]);
    if !cruise_model(model, is_car, is_bike, is_bicycle) {
        return false;
    }
    let Some(seat) = call1(host, GET_DRIVER_SEAT_INDEX, &veh) else { return false };
    let Some(driver) = call2(host, GET_PED_IN_VEHICLE_SEAT, &[veh[0], veh[1], seat]) else { return false };
    driver == ped
}

/// Hold the set speed for this frame. Player throttle still wins when it is higher.
pub fn hold(host: Host, pedals: Pedals, player: Pedals) {
    if player.throttle <= pedals.throttle + 0.04 {
        set_throttle(host, pedals.throttle);
    }
    if pedals.brake > 0.02 && player.brake < BRAKE_CANCEL {
        set_brake(host, pedals.brake);
    }
}

pub fn natives_ready(host: Host) -> bool {
    let n = host.natives();
    n.exists(GET_CONTROL_UNBOUND_NORMAL) && n.exists(SET_CONTROL_VALUE_NEXT_FRAME) && n.exists(GET_DRIVER_SEAT_INDEX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// A simple car: `power` m/s² at full throttle, thinning out to its top speed, on a slope.
    struct Car {
        power: f32,
        top: f32,
        slope: f32,
        engine: f32,
    }

    impl Car {
        fn new(power: f32, top: f32, slope: f32) -> Self {
            Self { power, top, slope, engine: 0.0 }
        }

        /// Speeds for `secs` seconds of cruise control.
        fn drive(&mut self, from: f32, target: f32, secs: f32) -> Vec<f32> {
            let (mut v, mut p, dt) = (from, Pedals::take_over(from, target), 1.0 / 60.0);
            (0..(secs / dt) as usize)
                .map(|_| {
                    p = approach(v, target, dt, p);
                    self.engine += (p.throttle - self.engine) * (dt / 0.2);
                    let drag = 0.4 + self.power * (v / self.top).powi(2);
                    v = (v + (self.engine * self.power - drag - 9.0 * p.brake - self.slope) * dt).max(0.0);
                    v
                })
                .collect()
        }
    }

    #[test]
    fn every_car_settles_on_the_set_speed_without_running_past_it() {
        for (power, top) in [(3.5, 38.0), (6.0, 55.0), (12.0, 75.0)] {
            for (from, target) in [(12.0, 28.0), (28.0, 28.0), (28.0, 14.0), (20.0, 21.0)] {
                let v = Car::new(power, top, 0.0).drive(from, target, 40.0);
                let last = &v[v.len() - 600..];
                assert!(last.iter().all(|v| (v - target).abs() < 0.5), "{power} {from}->{target}: {:?}", last.last());
                let past = v.iter().map(|v| if target >= from { v - target } else { target - v }).fold(0.0, f32::max);
                assert!(past < 1.0, "{power} {from}->{target}: {past} past");
            }
        }
    }

    #[test]
    fn starting_at_the_current_speed_hardly_changes_it() {
        for (power, top) in [(3.5, 38.0), (12.0, 75.0)] {
            let v = Car::new(power, top, 0.0).drive(25.0, 25.0, 30.0);
            assert!(v.iter().all(|v| (v - 25.0).abs() < 1.6), "{:?}", v.iter().copied().fold(25.0, f32::min));
        }
    }

    #[test]
    fn hills_are_learned() {
        for slope in [1.0, -1.0] {
            let v = Car::new(6.0, 55.0, slope).drive(20.0, 20.0, 40.0);
            assert!((v[v.len() - 1] - 20.0).abs() < 0.6, "{slope}: {}", v[v.len() - 1]);
        }
    }

    #[test]
    fn a_single_frame_never_jumps_the_pedals() {
        let up = approach(10.0, 40.0, 1.0 / 60.0, Pedals { speed: 10.0, ..Pedals::default() });
        assert!(up.throttle <= THROTTLE_RATE / 60.0 + 1e-6);
        let down = approach(40.0, 10.0, 1.0 / 60.0, Pedals { throttle: 0.8, trim: 0.8, speed: 40.0, ..Pedals::default() });
        assert!(down.throttle >= 0.8 - THROTTLE_OFF_RATE / 60.0 - 1e-6 && down.brake <= BRAKE_RATE / 60.0 + 1e-6);
    }

    #[test]
    fn a_crash_drop_lets_the_tempomat_go() {
        let mut watch = Watch::start(22.0);
        assert_eq!(watch_step(&mut watch, 21.6, 22.0, 0.2, 1.0 / 60.0), None);
        assert_eq!(watch_step(&mut watch, 16.0, 22.0, 0.4, 1.0 / 60.0), Some("impact"));
    }

    #[test]
    fn ordinary_slowing_does_not_look_like_a_crash() {
        let mut watch = Watch::start(22.0);
        let mut speed = 22.0;
        for _ in 0..30 {
            speed -= 0.08;
            assert_eq!(watch_step(&mut watch, speed, 22.0, 0.0, 1.0 / 60.0), None, "{speed}");
        }
    }

    #[test]
    fn a_partial_pedal_holds_the_key_for_part_of_the_cycle() {
        let mut phase = 0.0;
        let mut on = 0;
        for _ in 0..120 {
            if pwm_on(0.5, &mut phase, 1.0 / 60.0) {
                on += 1;
            }
        }
        assert!(on > 40 && on < 80, "{on}");
        assert!(!pwm_on(0.0, &mut phase, 1.0 / 60.0));
        assert!(pwm_on(1.0, &mut phase, 1.0 / 60.0));
    }

    #[test]
    fn a_brake_keeps_the_saved_speed_and_leaving_the_car_wipes_it() {
        assert!(!forgets_saved_speed("brake"));
        assert!(!forgets_saved_speed("hotkey"));
        assert!(!forgets_saved_speed("reverse"));
        assert!(!forgets_saved_speed("impact"));
        assert!(!forgets_saved_speed("stuck"));
        assert!(!forgets_saved_speed("pause menu"));
        assert!(forgets_saved_speed("on foot"));
        assert!(forgets_saved_speed("left the car"));
        assert!(forgets_saved_speed("turned off"));
    }

    #[test]
    fn switching_cruise_back_on_resumes_the_saved_speed() {
        assert_eq!(engage_target(0.0, 18.0), Some(18.0));
        assert_eq!(engage_target(24.0, 12.0), Some(24.0));
        assert_eq!(engage_target(24.0, 4.0), None);
        assert_eq!(engage_target(0.0, 4.0), None);
    }

    #[test]
    fn faster_and_slower_work_before_cruise_holds() {
        assert_eq!(nudged(24.0, 10.0, 2, 1.0), 26.0);
        assert_eq!(nudged(0.0, 18.0, -1, 1.0), 17.0);
        assert_eq!(nudged(0.0, 0.0, 1, 1.0), MIN_MS + 1.0);
        assert_eq!(nudged(MIN_MS, 20.0, -3, 1.0), MIN_MS);
    }

    #[test]
    fn cruise_step_is_in_the_current_units() {
        assert!((step_ms(1, false) * 2.236_936 - 1.0).abs() < 0.001);
        assert!((step_ms(5, false) * 2.236_936 - 5.0).abs() < 0.001);
        assert!((step_ms(2, true) * 3.6 - 2.0).abs() < 0.001);
        assert!((step_ms(0, false) * 2.236_936 - 1.0).abs() < 0.001);
        assert!((step_ms(40, true) * 3.6 - 20.0).abs() < 0.001);
    }

    #[test]
    fn cruise_stays_off_on_bicycles() {
        let bmx = 0x70D5_4E4D_4361_6BCB;
        let scorcher = 0xB8A9_409B_D69C_586C;
        let sanchez = 0x10D3_23D5_55AC_74DB;
        let banshee = 0x4892_BE1F_9E76_DE37;
        assert!(!cruise_model(bmx, false, true, true));
        assert!(!cruise_model(bmx, false, true, false));
        assert!(!cruise_model(scorcher, false, true, false));
        assert!(cruise_model(sanchez, false, true, false));
        assert!(cruise_model(banshee, true, false, false));
        assert!(!cruise_model(0, false, false, false));
    }

    /// Presses (down, up, in ms) on one side; when cruise was asked for, and when the game saw the button.
    fn presses(mode: PadMode, presses: &[(u64, u64)]) -> (Vec<u64>, Vec<u64>) {
        let (bit, t0) = (1 << 8, Instant::now());
        let (mut side, mut prev) = (SideTap::default(), 0);
        let (mut acts, mut seen) = (Vec::new(), Vec::new());
        for ms in (0..3000).step_by(10) {
            let buttons = if presses.iter().any(|(a, b)| (*a..*b).contains(&ms)) { bit } else { 0 };
            let (out, act) = pad_side(buttons | 1, prev, bit, t0 + Duration::from_millis(ms), &mut side, mode);
            assert_eq!(out & 1, 1, "the other buttons are left alone");
            if act == SideAct::Cruise {
                acts.push(ms);
            }
            if out & bit != 0 {
                seen.push(ms);
            }
            prev = buttons;
        }
        (acts, seen)
    }

    #[test]
    fn cruise_only_answers_every_press_at_once() {
        // slow, quick and very quick presses alike
        let (acts, seen) = presses(PadMode::Direct, &[(0, 200), (300, 380), (420, 470), (500, 560)]);
        assert_eq!(acts, [200, 380, 470, 560]);
        assert!(seen.is_empty(), "never blinks");
    }

    #[test]
    fn one_press_and_double_press_split_cruise_from_the_blinkers() {
        let (acts, seen) = presses(PadMode::Single, &[(0, 150)]);
        assert!(acts.len() == 1 && seen.is_empty());
        let (acts, seen) = presses(PadMode::Single, &[(0, 150), (300, 450)]);
        assert!(acts.is_empty() && !seen.is_empty());
        let (acts, seen) = presses(PadMode::Double, &[(0, 150)]);
        assert!(acts.is_empty() && !seen.is_empty());
        let (acts, seen) = presses(PadMode::Double, &[(0, 150), (300, 450)]);
        assert!(acts.len() == 1 && seen.is_empty());
    }

    #[test]
    fn a_dpad_hold_still_reaches_the_game() {
        for mode in [PadMode::Double, PadMode::Single, PadMode::Direct] {
            let (acts, seen) = presses(mode, &[(0, 900)]);
            assert!(acts.is_empty(), "{mode:?}");
            assert_eq!((seen[0], seen[seen.len() - 1]), (250, 890), "{mode:?}");
        }
    }

    #[test]
    fn left_sets_or_slows_and_right_resumes_or_speeds_up() {
        assert_eq!(pad_cruise(false, false), PadCruise::SetCurrent);
        assert_eq!(pad_cruise(true, false), PadCruise::Resume);
        assert_eq!(pad_cruise(false, true), PadCruise::Slower);
        assert_eq!(pad_cruise(true, true), PadCruise::Faster);
    }

    #[test]
    fn a_stuck_car_lets_the_tempomat_go() {
        let mut watch = Watch::start(0.2);
        let mut why = None;
        for _ in 0..40 {
            why = watch_step(&mut watch, 0.2, 12.0, 1.0, 1.0 / 60.0);
            if why.is_some() {
                break;
            }
        }
        assert_eq!(why, Some("stuck"));
    }
}
