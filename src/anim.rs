use crate::rng::Rng;
use crate::wheel::{Layout, Pocket, TAU};

pub const ALLOWED_FPS: [u32; 4] = [10, 20, 25, 50];
pub const SPIN_MIN_MS: u32 = 4000;
pub const SPIN_MAX_MS: u32 = 9500;
pub const HOLD_MS: u32 = 1500;
pub const HOLD_ANIM_MS: u32 = 1200;
pub const HOLD_STATIC_MS: u32 = 300;
pub const TRACK_R: f64 = 183.0;
pub const TOUCHDOWN_R: f64 = 126.0;
pub const REST_R: f64 = 125.4;

/// All pacing values are on-screen seconds/revs/pockets and live here so the
/// cinematic timing can be tuned in one place.
#[allow(dead_code)]
pub struct Pacing {
    pub spin_min_ms: u32,
    pub spin_max_ms: u32,
    pub tail_ratio: f64,
    pub tail_min_ms: f64,
    pub tail_max_ms: f64,
    pub wheel_min_rev_s: f64,
    pub wheel_max_rev_s: f64,
    pub track_launch_min: f64,
    pub track_launch_max: f64,
    pub track_drop_min: f64,
    pub track_drop_max: f64,
    pub track_power: f64,
    pub track_laps_min: f64,
    pub track_laps_max: f64,
    pub first_lap_min_s: f64,
    pub last_lap_min_s: f64,
    pub last_lap_max_s: f64,
    pub short_track_s: f64,
    pub short_last_lap_min_s: f64,
    pub track_decay_window_s: f64,
    pub track_decay_min: f64,
    pub track_cliff_window_s: f64,
    pub track_cliff_frac: f64,
    pub track_quarter_frac: f64,
    pub track_quarter_max_frac: f64,
    pub drop_min_s: f64,
    pub drop_max_s: f64,
    pub drop_rise_max: f64,
    pub hop_min: usize,
    pub hop_max: usize,
    pub hop_first_min_s: f64,
    pub hop_first_max_s: f64,
    pub hop_e_min: f64,
    pub hop_e_max: f64,
    pub hop_speed_loss_min: f64,
    pub touchdown_rel_max_ppf: f64,
    pub post_hop_max_ppf: f64,
    pub roll_min_s: f64,
    pub roll_max_s: f64,
    pub roll_v_min_ppf: f64,
    pub roll_v_max_ppf: f64,
    pub roll_decel_min_ppf2: f64,
    pub roll_decel_max_ppf2: f64,
    pub last800_max_ppf: f64,
    pub last3_min_ms: f64,
    pub teeter_chance: f64,
    pub teeter_min_ms: f64,
    pub teeter_max_ms: f64,
    pub teeter_dist_min_ppf: f64,
    pub teeter_dist_max_ppf: f64,
    pub teeter_arrival_min_ppf: f64,
    pub teeter_arrival_max_ppf: f64,
    pub wheel_brake_s: f64,
    pub wheel_stop_offset_ms: f64,
    pub d_pockets_min: f64,
    pub d_pockets_max: f64,
    pub reveal_start_ms: f64,
    pub reveal_duration_ms: f64,
}

pub const PACING: Pacing = Pacing {
    spin_min_ms: 4000,
    spin_max_ms: 9500,
    tail_ratio: 0.4,
    tail_min_ms: 2200.0,
    tail_max_ms: 4000.0,
    wheel_min_rev_s: 0.08,
    wheel_max_rev_s: 0.13,
    track_launch_min: 1.0,
    track_launch_max: 1.3,
    track_drop_min: 0.55,
    track_drop_max: 0.70,
    track_power: 1.3,
    track_laps_min: 1.5,
    track_laps_max: 10.0,
    first_lap_min_s: 0.75,
    last_lap_min_s: 1.40,
    last_lap_max_s: 1.80,
    short_track_s: 1.95,
    short_last_lap_min_s: 1.15,
    track_decay_window_s: 1.0,
    track_decay_min: 0.04,
    track_cliff_window_s: 0.25,
    track_cliff_frac: 0.10,
    track_quarter_frac: 0.25,
    track_quarter_max_frac: 0.92,
    drop_min_s: 0.70,
    drop_max_s: 1.00,
    drop_rise_max: 1.15,
    hop_min: 4,
    hop_max: 6,
    hop_first_min_s: 0.30,
    hop_first_max_s: 0.42,
    hop_e_min: 0.55,
    hop_e_max: 0.65,
    hop_speed_loss_min: 0.35,
    touchdown_rel_max_ppf: 40.0,
    post_hop_max_ppf: 26.0,
    roll_min_s: 1.0,
    roll_max_s: 2.0,
    roll_v_min_ppf: 10.0,
    roll_v_max_ppf: 18.0,
    roll_decel_min_ppf2: 10.0,
    roll_decel_max_ppf2: 14.0,
    last800_max_ppf: 8.0,
    last3_min_ms: 600.0,
    teeter_chance: 0.65,
    teeter_min_ms: 250.0,
    teeter_max_ms: 450.0,
    teeter_dist_min_ppf: 0.45,
    teeter_dist_max_ppf: 0.55,
    teeter_arrival_min_ppf: 2.0,
    teeter_arrival_max_ppf: 3.0,
    wheel_brake_s: 1.2,
    wheel_stop_offset_ms: 500.0,
    d_pockets_min: 8.0,
    d_pockets_max: 20.0,
    reveal_start_ms: 300.0,
    reveal_duration_ms: 280.0,
};

pub fn tail_target_ms(spin_ms: u32) -> f64 {
    ((spin_ms as f64 * PACING.tail_ratio).clamp(PACING.tail_min_ms, PACING.tail_max_ms)).round()
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum EndAt {
    Top,
    #[default]
    Random,
}

impl EndAt {
    pub fn name(self) -> &'static str {
        match self {
            EndAt::Top => "top",
            EndAt::Random => "random",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SpinSpec {
    Random,
    Fixed(u32),
    Range(u32, u32),
}

fn round10(v: u32) -> u32 {
    ((v + 5) / 10) * 10
}

impl Default for SpinSpec {
    fn default() -> Self {
        SpinSpec::Random
    }
}

impl SpinSpec {
    pub fn parse(s: &str) -> Result<Self, String> {
        let (lo, hi) = match s.split_once(':') {
            Some((a, b)) => {
                let lo = a
                    .parse::<u32>()
                    .map_err(|_| format!("invalid --spin-ms {s:?}"))?;
                let hi = b
                    .parse::<u32>()
                    .map_err(|_| format!("invalid --spin-ms {s:?}"))?;
                (lo, hi)
            }
            None => {
                let v = s
                    .parse::<u32>()
                    .map_err(|_| format!("invalid --spin-ms {s:?}"))?;
                (v, v)
            }
        };
        if lo < SPIN_MIN_MS || hi > SPIN_MAX_MS || lo > hi {
            return Err(format!(
                "--spin-ms must be {SPIN_MIN_MS}..{SPIN_MAX_MS} ms, optionally MIN:MAX"
            ));
        }
        let lo = round10(lo).clamp(SPIN_MIN_MS, SPIN_MAX_MS);
        let hi = round10(hi).clamp(SPIN_MIN_MS, SPIN_MAX_MS);
        if lo > hi {
            return Err("--spin-ms range is empty after rounding to 10 ms".into());
        }
        Ok(if lo == hi {
            SpinSpec::Fixed(lo)
        } else {
            SpinSpec::Range(lo, hi)
        })
    }

    pub fn bounds(self) -> (u32, u32) {
        match self {
            SpinSpec::Random => (SPIN_MIN_MS, SPIN_MAX_MS),
            SpinSpec::Fixed(v) => (v, v),
            SpinSpec::Range(a, b) => (a, b),
        }
    }

    pub fn choose(self, rng: &mut Rng) -> u32 {
        let (lo, hi) = self.bounds();
        if lo == hi {
            return lo;
        }
        let steps = (hi - lo) / 10;
        lo + rng.range_u32(0, steps + 1) * 10
    }

    pub fn key(self) -> String {
        match self {
            SpinSpec::Random => "rand".into(),
            SpinSpec::Fixed(v) => format!("s{v}"),
            SpinSpec::Range(a, b) => format!("r{a}-{b}"),
        }
    }

    pub fn label(self) -> String {
        match self {
            SpinSpec::Random => "random 4000-9500".into(),
            SpinSpec::Fixed(v) => format!("{v} ms"),
            SpinSpec::Range(a, b) => format!("{a}-{b} ms"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Timeline {
    pub duration_ms: u32,
    pub frame_delay_cs: u32,
    pub settle_ms: u32,
    pub hold_ms: u32,
    pub fps: u32,
    pub frame_ms: u32,
    pub frame_times_ms: Vec<u32>,
    pub delays_cs: Vec<u16>,
}

impl Timeline {
    pub fn new(spin_ms: u32, fps: u32) -> Result<Self, String> {
        if !ALLOWED_FPS.contains(&fps) {
            return Err(format!(
                "invalid --fps {fps}: allowed values are 10, 20, 25, 50"
            ));
        }
        Self::with_delay(spin_ms, 100 / fps)
    }

    pub fn with_delay(spin_ms: u32, delay_cs: u32) -> Result<Self, String> {
        if delay_cs == 0 || delay_cs > 100 {
            return Err(format!("invalid frame delay {delay_cs} cs"));
        }
        if !(SPIN_MIN_MS..=SPIN_MAX_MS).contains(&spin_ms) {
            return Err(format!(
                "--spin-ms must be between {SPIN_MIN_MS} and {SPIN_MAX_MS}"
            ));
        }
        let settle_ms = round10(spin_ms).clamp(SPIN_MIN_MS, SPIN_MAX_MS);
        let frame_ms = delay_cs * 10;
        if HOLD_ANIM_MS % frame_ms != 0 || frame_ms > HOLD_ANIM_MS {
            return Err(format!("frame delay {delay_cs} cs does not fit the hold"));
        }
        let mut frame_times_ms = Vec::new();
        let mut delays_cs = Vec::new();
        let mut t = 0u32;
        while t + frame_ms < settle_ms {
            frame_times_ms.push(t);
            delays_cs.push(delay_cs as u16);
            t += frame_ms;
        }
        if t + frame_ms == settle_ms {
            frame_times_ms.push(t);
            delays_cs.push(delay_cs as u16);
        } else {
            frame_times_ms.push(t);
            delays_cs.push(((settle_ms - t) / 10) as u16);
        }
        frame_times_ms.push(settle_ms);
        delays_cs.push(delay_cs as u16);
        let anim_frames = HOLD_ANIM_MS / frame_ms;
        for k in 1..=anim_frames {
            frame_times_ms.push(settle_ms + k * frame_ms);
            delays_cs.push(if k == anim_frames {
                (HOLD_STATIC_MS / 10) as u16
            } else {
                delay_cs as u16
            });
        }
        let duration_ms = settle_ms + HOLD_MS;
        debug_assert_eq!(
            delays_cs.iter().map(|&v| v as u32).sum::<u32>() * 10,
            duration_ms
        );
        Ok(Self {
            duration_ms,
            frame_delay_cs: delay_cs,
            settle_ms,
            hold_ms: HOLD_MS,
            fps: 1000 / frame_ms,
            frame_ms,
            frame_times_ms,
            delays_cs,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase {
    Track,
    Drop,
    Hop,
    Roll,
    Teeter,
    Jiggle,
    Rest,
}

impl Phase {
    pub fn name(self) -> &'static str {
        match self {
            Phase::Track => "track",
            Phase::Drop => "drop",
            Phase::Hop => "hop",
            Phase::Roll => "roll",
            Phase::Teeter => "teeter",
            Phase::Jiggle => "jiggle",
            Phase::Rest => "rest",
        }
    }
}

#[derive(Clone, Debug)]
struct RelSegment {
    start_ms: f64,
    end_ms: f64,
    rel0: f64,
    rel1: f64,
    kind: Phase,
    radial_amp: f64,
}

#[derive(Clone, Debug)]
pub struct FretTick {
    pub start_ms: f64,
    pub end_ms: f64,
}

#[derive(Clone, Debug)]
struct DropHit {
    u: f64,
    factor: f64,
}

#[derive(Clone, Debug)]
struct Schedule {
    drop_s: f64,
    k_hops: usize,
    hop_times: Vec<f64>,
    hop_distances: Vec<f64>,
    roll_main_s: f64,
    roll_main_dist: f64,
    roll_creep_s: f64,
    roll_creep_dist: f64,
    roll_final_s: f64,
    roll_final_dist: f64,
    roll_v0_ppf: f64,
    roll_decel: f64,
    teeter_s: f64,
    teetered: bool,
    extra_s: f64,
    tail_s: f64,
    track_s: f64,
    t_touch: f64,
    u0_ppf: f64,
    u1_ppf: f64,
    w_touch: f64,
    w_drop: f64,
    w0: f64,
    track_revs: f64,
    first_lap_s: f64,
    last_lap_s: f64,
    d_pockets: f64,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct SpinPlan {
    pub layout: Layout,
    pub target: Pocket,
    pub target_angle: f64,
    pub settle_ms: u32,
    pub end_at: EndAt,
    pub seed: u64,

    pub wheel_dir: f64,
    pub wheel_v0: f64,
    pub wheel_start: f64,
    pub wheel_final_angle: f64,
    pub wheel_brake_start_ms: f64,
    pub wheel_stop_ms: f64,
    pub wheel_total_rot: f64,

    pub ball_dir: f64,
    pub rel_dir: f64,
    pub track_start_abs: f64,
    pub track_leave_ms: u32,
    pub track_s: f64,
    pub track_w0: f64,
    pub track_w_drop: f64,
    pub track_revs: f64,
    pub first_lap_ms: f64,
    pub last_lap_ms: f64,

    pub t_touch_ms: f64,
    pub drop_ms: f64,
    pub drop_rise: f64,
    pub w_touch: f64,
    pub u0: f64,
    pub u1: f64,
    pub drop_base_ratio: f64,
    drop_hits: Vec<DropHit>,
    pub drop_angle_revs: f64,
    pub touchdown_abs: f64,
    pub touchdown_rel: f64,
    pub d_pockets: f64,
    pub hop_count: usize,
    pub roll_count: usize,
    pub last_hop_pockets: f64,
    pub last600_pockets: f64,
    pub after_s: f64,
    pub roll_s: f64,
    pub roll_v0_ppf: f64,
    pub roll_decel: f64,
    pub roll_last800_ppf: f64,
    pub last3_ms: f64,
    pub teeter_ms: f64,
    pub teeter_dist: f64,
    pub teetered: bool,
    pub tail_expected_ms: f64,
    pub fret_ticks: Vec<FretTick>,

    pub sparkle_phase: f64,

    drop_cum: Vec<f64>,
    rel_segments: Vec<RelSegment>,
}

#[inline]
fn smoothstep(edge0: f64, edge1: f64, x: f64) -> f64 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn smooth01(x: f64) -> f64 {
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn wrap(x: f64) -> f64 {
    (x + std::f64::consts::PI).rem_euclid(TAU) - std::f64::consts::PI
}

fn last600_from_segments(segments: &[RelSegment], settle_s: f64, slot: f64) -> f64 {
    let cutoff = (settle_s * 1000.0 - 600.0).max(0.0);
    let mut total = 0.0;
    for seg in segments {
        if seg.end_ms <= cutoff {
            continue;
        }
        let start = seg.start_ms.max(cutoff);
        let end = seg.end_ms;
        if end > start {
            let u = (end - start) / (seg.end_ms - seg.start_ms).max(1e-9);
            total += (seg.rel1 - seg.rel0).abs() / slot * u;
        }
    }
    total
}

fn track_revs_formula(w0: f64, wd: f64, track_s: f64, t: f64) -> f64 {
    let t = t.clamp(0.0, track_s);
    let s = (t / track_s).clamp(0.0, 1.0);
    wd * t
        + (w0 - wd) * track_s / (PACING.track_power + 1.0)
            * (1.0 - (1.0 - s).powf(PACING.track_power + 1.0))
}

fn track_speed_formula(w0: f64, wd: f64, track_s: f64, t: f64) -> f64 {
    let s = (t.clamp(0.0, track_s) / track_s).clamp(0.0, 1.0);
    wd + (w0 - wd) * (1.0 - s).powf(PACING.track_power)
}

fn track_revs_total(w0: f64, wd: f64, track_s: f64) -> f64 {
    track_revs_formula(w0, wd, track_s, track_s)
}

fn track_time_for_revs(w0: f64, wd: f64, track_s: f64, revs: f64) -> f64 {
    if revs <= 0.0 {
        return 0.0;
    }
    if revs >= track_revs_total(w0, wd, track_s) {
        return track_s;
    }
    let mut lo = 0.0;
    let mut hi = track_s;
    for _ in 0..48 {
        let mid = 0.5 * (lo + hi);
        if track_revs_formula(w0, wd, track_s, mid) < revs {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

fn track_lap_metrics(w0: f64, wd: f64, track_s: f64) -> Option<(f64, f64, f64)> {
    let laps = track_revs_total(w0, wd, track_s);
    if !(PACING.track_laps_min..=PACING.track_laps_max).contains(&laps) {
        return None;
    }
    let first = track_time_for_revs(w0, wd, track_s, 1.0);
    if first < PACING.first_lap_min_s {
        return None;
    }
    let last = track_s - track_time_for_revs(w0, wd, track_s, laps - 1.0);
    let last_min = if track_s < PACING.short_track_s {
        PACING.short_last_lap_min_s
    } else {
        PACING.last_lap_min_s
    };
    if !(last_min..=PACING.last_lap_max_s).contains(&last) {
        return None;
    }
    // Largest 250 ms speed drop is at launch for this convex decay.
    let dt = PACING.track_cliff_window_s.min(track_s);
    let cliff = (w0 - wd) * (1.0 - (1.0 - dt / track_s).powf(PACING.track_power));
    if cliff > PACING.track_cliff_frac * w0 + 1e-12 {
        return None;
    }
    // Relative decay is strongest in the final full second.
    if track_s >= PACING.track_decay_window_s {
        let t = track_s - PACING.track_decay_window_s;
        let a = track_speed_formula(w0, wd, track_s, t);
        let b = track_speed_formula(w0, wd, track_s, t + PACING.track_decay_window_s);
        if (a - b) / a < PACING.track_decay_min - 1e-12 {
            return None;
        }
    }
    let quarter = track_speed_formula(w0, wd, track_s, track_s * PACING.track_quarter_frac);
    if quarter > PACING.track_quarter_max_frac * w0 + 1e-12 {
        return None;
    }
    Some((laps, first, last))
}

fn wheel_brake_start_s(_wheel_v0: f64, settle_s: f64, track_s: f64) -> f64 {
    let stop = settle_s - PACING.wheel_stop_offset_ms / 1000.0;
    (stop - PACING.wheel_brake_s).max(track_s).max(0.0)
}

fn wheel_stop_s(settle_s: f64) -> f64 {
    settle_s - PACING.wheel_stop_offset_ms / 1000.0
}

fn wheel_rot_formula(v0: f64, settle_s: f64, track_s: f64, t: f64) -> f64 {
    let start = wheel_brake_start_s(v0, settle_s, track_s);
    let stop = wheel_stop_s(settle_s);
    let t = t.clamp(0.0, settle_s + HOLD_MS as f64 / 1000.0);
    if t <= start {
        return v0 * t;
    }
    let d = (stop - start).max(1e-9);
    if t <= stop {
        let u = (t - start) / d;
        return v0 * start + v0 * d / 4.0 * (1.0 - (1.0 - u).powi(4));
    }
    v0 * start + v0 * (stop - start) / 4.0
}

fn wheel_speed_formula(v0: f64, settle_s: f64, track_s: f64, t: f64) -> f64 {
    let start = wheel_brake_start_s(v0, settle_s, track_s);
    let stop = wheel_stop_s(settle_s);
    if t <= start {
        v0
    } else if t >= stop {
        0.0
    } else {
        let u = (t - start) / (stop - start).max(1e-9);
        v0 * (1.0 - u).powi(3)
    }
}

fn rel_at_segments(segments: &[RelSegment], t_ms: f64) -> f64 {
    if segments.is_empty() {
        return 0.0;
    }
    if t_ms <= segments[0].start_ms {
        return segments[0].rel0;
    }
    for seg in segments {
        if t_ms <= seg.end_ms {
            let u = ((t_ms - seg.start_ms) / (seg.end_ms - seg.start_ms).max(1e-9)).clamp(0.0, 1.0);
            return seg.rel0 + (seg.rel1 - seg.rel0) * u;
        }
    }
    segments.last().unwrap().rel1
}

fn last3_ms_from_segments(
    segments: &[RelSegment],
    settle_s: f64,
    slot: f64,
    touchdown_rel: f64,
) -> f64 {
    let total = (rel_at_segments(segments, settle_s * 1000.0) - touchdown_rel).abs() / slot;
    if total <= 3.0 {
        return settle_s * 1000.0;
    }
    let need = total - 3.0;
    let mut covered = 0.0;
    for seg in segments {
        let d = (seg.rel1 - seg.rel0).abs() / slot;
        if d <= 1e-9 {
            continue;
        }
        if covered + d >= need {
            let u = (need - covered) / d;
            let t = seg.start_ms + (seg.end_ms - seg.start_ms) * u;
            return (settle_s * 1000.0 - t).max(0.0);
        }
        covered += d;
    }
    0.0
}

fn last800_speed_ppf(segments: &[RelSegment], settle_s: f64, slot: f64) -> f64 {
    let mut max_v: f64 = 0.0;
    let start = (settle_s * 1000.0 - 800.0).max(0.0);
    let mut t = start;
    while t < settle_s * 1000.0 - 1.0 {
        let a = rel_at_segments(segments, t);
        let b = rel_at_segments(segments, (t + 5.0).min(settle_s * 1000.0));
        let v = (b - a).abs() / slot / 0.005;
        max_v = max_v.max(v);
        t += 5.0;
    }
    max_v
}

impl SpinPlan {
    pub fn new(layout: Layout, target: Pocket, settle_ms: u32, seed: u64, end_at: EndAt) -> Self {
        let settle_ms = round10(settle_ms).clamp(SPIN_MIN_MS, SPIN_MAX_MS);
        let settle_s = settle_ms as f64 / 1000.0;
        let target_angle = layout.pocket_angle(target);
        let n = layout.pockets().len();
        let slot = TAU / n as f64;
        let mut rng = Rng::new(seed);

        // Fixed screen directions: ball clockwise, wheel counter-clockwise.
        let wheel_dir = -1.0;
        let ball_dir = 1.0;
        let rel_dir = 1.0;
        let short_spin = settle_s < 5.0;
        let wheel_v0 = rng.range(
            PACING.wheel_min_rev_s,
            if short_spin {
                0.10
            } else {
                PACING.wheel_max_rev_s
            },
        );
        let wheel_final_angle = match end_at {
            EndAt::Top => -std::f64::consts::FRAC_PI_2 - target_angle,
            EndAt::Random => rng.range(0.0, TAU),
        };

        let tail_expected_ms = tail_target_ms(settle_ms);
        let sched =
            Self::choose_schedule(&mut rng, settle_s, n, wheel_v0, tail_expected_ms / 1000.0)
                .unwrap_or_else(|| {
                    panic!(
                        "no feasible spin schedule for {settle_ms} ms, layout {}, target {}",
                        layout.name(),
                        target
                    )
                });

        let wheel_stop_ms = wheel_stop_s(settle_s) * 1000.0;
        let wheel_brake_start_ms = wheel_brake_start_s(wheel_v0, settle_s, sched.track_s) * 1000.0;
        let wheel_total_rot = wheel_rot_formula(wheel_v0, settle_s, sched.track_s, settle_s);
        let wheel_start = wheel_final_angle - wheel_dir * TAU * wheel_total_rot;

        let t_touch_ms = sched.t_touch * 1000.0;
        let wheel_touch = wheel_start
            + wheel_dir * TAU * wheel_rot_formula(wheel_v0, settle_s, sched.track_s, sched.t_touch);
        let touchdown_rel = target_angle - rel_dir * slot * sched.d_pockets;
        let touchdown_abs = wheel_touch + touchdown_rel;

        let hit_count = rng.range_u32(2, 4) as usize;
        let mut hits = Vec::new();
        for _ in 0..hit_count {
            hits.push(DropHit {
                u: rng.range(0.42, 0.72),
                factor: rng.range(0.80, 1.20),
            });
        }
        hits.sort_by(|a, b| a.u.partial_cmp(&b.u).unwrap());
        let prod: f64 = hits.iter().map(|h| h.factor).product();
        let drop_base_ratio = sched.w_touch / (sched.w_drop * prod);
        let steps = 512usize;
        let mut drop_cum = Vec::with_capacity(steps + 1);
        drop_cum.push(0.0);
        let mut acc = 0.0;
        for i in 0..steps {
            let u = (i as f64 + 0.5) / steps as f64;
            let mut v = sched.w_drop * (1.0 + (drop_base_ratio - 1.0) * u);
            for h in &hits {
                if u >= h.u {
                    v *= h.factor;
                }
            }
            acc += v * sched.drop_s / steps as f64;
            drop_cum.push(acc);
        }
        let drop_angle_revs = acc;
        let track_leave_abs = touchdown_abs - ball_dir * TAU * drop_angle_revs;
        let track_start_abs = track_leave_abs - ball_dir * TAU * sched.track_revs;

        let mut segments = Vec::new();
        let mut rel = touchdown_rel;
        let mut cum_time = sched.t_touch;
        for i in 0..sched.k_hops {
            let t = sched.hop_times[i];
            let dist = sched.hop_distances[i];
            segments.push(RelSegment {
                start_ms: cum_time * 1000.0,
                end_ms: (cum_time + t) * 1000.0,
                rel0: rel,
                rel1: rel + rel_dir * slot * dist,
                kind: Phase::Hop,
                radial_amp: 7.0,
            });
            rel += rel_dir * slot * dist;
            cum_time += t;
        }

        // Roll: split the constant-decel main roll into short linear steps so
        // the trace and the fret ticks follow the deceleration closely.
        let main_steps = ((sched.roll_main_s / 0.05).ceil() as usize).max(3);
        let dt = sched.roll_main_s / main_steps as f64;
        let mut main_dist = 0.0;
        for j in 0..main_steps {
            let t0 = j as f64 * dt;
            let t1 = t0 + dt;
            let d = sched.roll_v0_ppf * dt - 0.5 * sched.roll_decel * (t1 * t1 - t0 * t0);
            main_dist += d.max(0.0);
        }
        let dist_scale = if main_dist > 1e-9 {
            sched.roll_main_dist / main_dist
        } else {
            1.0
        };
        for j in 0..main_steps {
            let t0 = j as f64 * dt;
            let t1 = t0 + dt;
            let d = (sched.roll_v0_ppf * dt - 0.5 * sched.roll_decel * (t1 * t1 - t0 * t0))
                .max(0.0)
                * dist_scale;
            segments.push(RelSegment {
                start_ms: cum_time * 1000.0,
                end_ms: (cum_time + dt) * 1000.0,
                rel0: rel,
                rel1: rel + rel_dir * slot * d,
                kind: Phase::Roll,
                radial_amp: 0.0,
            });
            rel += rel_dir * slot * d;
            cum_time += dt;
        }
        if sched.roll_creep_s > 0.0 {
            segments.push(RelSegment {
                start_ms: cum_time * 1000.0,
                end_ms: (cum_time + sched.roll_creep_s) * 1000.0,
                rel0: rel,
                rel1: rel + rel_dir * slot * sched.roll_creep_dist,
                kind: Phase::Roll,
                radial_amp: 0.0,
            });
            rel += rel_dir * slot * sched.roll_creep_dist;
            cum_time += sched.roll_creep_s;
        }
        if sched.teeter_s > 0.0 {
            segments.push(RelSegment {
                start_ms: cum_time * 1000.0,
                end_ms: (cum_time + sched.teeter_s) * 1000.0,
                rel0: rel,
                rel1: rel,
                kind: Phase::Teeter,
                radial_amp: 6.6,
            });
            cum_time += sched.teeter_s;
        }
        if sched.roll_final_s > 0.0 {
            // Final forward fall from the last fret into the target: decelerate
            // from the teeter arrival speed to zero over <= 0.55 pocket.
            let v_final = 2.0 * sched.roll_final_dist / sched.roll_final_s;
            let decel_final = v_final / sched.roll_final_s;
            let steps = ((sched.roll_final_s / 0.03).ceil() as usize).max(3);
            let dt = sched.roll_final_s / steps as f64;
            let mut moved = 0.0;
            for j in 0..steps {
                let t0 = j as f64 * dt;
                let t1 = t0 + dt;
                let d = v_final * dt - 0.5 * decel_final * (t1 * t1 - t0 * t0);
                moved += d.max(0.0);
                segments.push(RelSegment {
                    start_ms: cum_time * 1000.0,
                    end_ms: (cum_time + dt) * 1000.0,
                    rel0: rel,
                    rel1: rel + rel_dir * slot * d.max(0.0),
                    kind: Phase::Roll,
                    radial_amp: -6.6,
                });
                rel += rel_dir * slot * d.max(0.0);
                cum_time += dt;
            }
            let _ = moved;
        }
        if sched.extra_s > 0.0 {
            segments.push(RelSegment {
                start_ms: cum_time * 1000.0,
                end_ms: settle_ms as f64,
                rel0: rel,
                rel1: rel,
                kind: Phase::Jiggle,
                radial_amp: 1.5,
            });
        }
        debug_assert!(segments.last().unwrap().end_ms <= settle_ms as f64 + 0.01);
        debug_assert!((rel - target_angle).abs() < 1e-6);

        // Fret crossings during the roll: a 3 px tick + 1.06 scale at each
        // crossing, sized to 40% of the gap to the next crossing (max 120 ms).
        let mut crossings = Vec::new();
        let mut covered = 0.0f64;
        for seg in &segments {
            let d = (seg.rel1 - seg.rel0).abs() / slot;
            if seg.kind == Phase::Roll && d > 1e-9 {
                let mut k = 1.0f64;
                while k <= sched.d_pockets - 0.55 {
                    let travel = sched.d_pockets - k;
                    if travel > covered && travel <= covered + d {
                        let u = (travel - covered) / d;
                        crossings.push(seg.start_ms + (seg.end_ms - seg.start_ms) * u);
                    }
                    k += 1.0;
                }
            }
            covered += d;
        }
        let drop_start = settle_s * 1000.0 - 140.0;
        let mut fret_ticks = Vec::with_capacity(crossings.len());
        for i in 0..crossings.len() {
            let next = crossings
                .get(i + 1)
                .copied()
                .unwrap_or((drop_start).max(crossings[i] + 1.0));
            let gap = (next - crossings[i]).max(1.0);
            let dur = (0.4 * gap).min(120.0);
            fret_ticks.push(FretTick {
                start_ms: crossings[i],
                end_ms: crossings[i] + dur,
            });
        }
        let last600 = last600_from_segments(&segments, settle_s, slot);
        let last3_ms = last3_ms_from_segments(&segments, settle_s, slot, touchdown_rel);
        let last800_ppf = last800_speed_ppf(&segments, settle_s, slot);

        let sparkle_phase = rng.range(0.0, TAU);

        Self {
            layout,
            target,
            target_angle,
            settle_ms,
            end_at,
            seed,
            wheel_dir,
            wheel_v0,
            wheel_start,
            wheel_final_angle,
            wheel_brake_start_ms,
            wheel_stop_ms,
            wheel_total_rot,
            ball_dir,
            rel_dir,
            track_start_abs,
            track_leave_ms: (sched.track_s * 1000.0).round() as u32,
            track_s: sched.track_s,
            track_w0: sched.w0,
            track_w_drop: sched.w_drop,
            track_revs: sched.track_revs,
            first_lap_ms: sched.first_lap_s * 1000.0,
            last_lap_ms: sched.last_lap_s * 1000.0,
            t_touch_ms,
            drop_ms: sched.drop_s * 1000.0,
            drop_rise: sched.w_touch / sched.w_drop,
            w_touch: sched.w_touch,
            u0: sched.u0_ppf,
            u1: sched.u1_ppf,
            drop_base_ratio,
            drop_hits: hits,
            drop_angle_revs,
            touchdown_abs,
            touchdown_rel,
            d_pockets: sched.d_pockets,
            hop_count: sched.k_hops,
            roll_count: 1,
            last_hop_pockets: sched.hop_distances.last().copied().unwrap_or(0.0),
            last600_pockets: last600,
            after_s: sched.tail_s,
            roll_s: sched.roll_main_s + sched.roll_creep_s + sched.teeter_s + sched.roll_final_s,
            roll_v0_ppf: sched.roll_v0_ppf,
            roll_decel: sched.roll_decel,
            roll_last800_ppf: last800_ppf,
            last3_ms,
            teeter_ms: sched.teeter_s * 1000.0,
            teeter_dist: sched.roll_final_dist,
            teetered: sched.teetered,
            tail_expected_ms,
            fret_ticks,
            sparkle_phase,
            drop_cum,
            rel_segments: segments,
        }
    }

    fn choose_schedule(
        rng: &mut Rng,
        settle_s: f64,
        n: usize,
        wheel_v0: f64,
        tail_expected_s: f64,
    ) -> Option<Schedule> {
        for _attempt in 0..20000 {
            let low_tail = tail_expected_s < 2.42;
            let wants_teeter = tail_expected_s >= 2.8 && rng.chance(PACING.teeter_chance);

            // Short tails and teeter spins use the compact 0.70 s drop and four
            // 300 ms hops so the roll has room.  Longer spins vary the drop.
            let compact = low_tail || wants_teeter || tail_expected_s < 2.9;
            let (drop_s, k_hops, hop_times, hop_e) = if compact {
                let e: f64 = 0.55;
                let t1 = 0.30;
                let ts: Vec<f64> = (0..4).map(|i| t1 * e.powi(i as i32)).collect();
                (0.70, 4, ts, e)
            } else {
                let drop_s = rng.range(0.70, 0.95);
                let k_hops =
                    rng.range_u32(PACING.hop_min as u32, PACING.hop_max as u32 + 1) as usize;
                let e = rng.range(0.58, 0.64);
                let t1 = rng.range(0.30, 0.38);
                let ts: Vec<f64> = (0..k_hops).map(|i| t1 * e.powi(i as i32)).collect();
                (drop_s, k_hops, ts, e)
            };
            let hop_total: f64 = hop_times.iter().sum();
            if !(0.5..=1.05).contains(&hop_total) {
                continue;
            }

            // Estimate the track exit speed from the nominal tail, then make
            // the roll start exactly where the last hop leaves the ball.
            let track_guess = (settle_s - tail_expected_s).max(1.6);
            let v_touch_guess =
                wheel_speed_formula(wheel_v0, settle_s, track_guess, track_guess + drop_s);
            let short_track = track_guess < PACING.short_track_s;
            let w_drop = if short_track {
                rng.range(0.65, PACING.track_drop_max)
            } else {
                rng.range(PACING.track_drop_min, PACING.track_drop_max)
            };
            let rise = rng.range(1.0, PACING.drop_rise_max);
            let w_touch = w_drop * rise;
            let u0_ppf = (w_touch + v_touch_guess) * n as f64;
            if u0_ppf > PACING.touchdown_rel_max_ppf {
                continue;
            }

            // Each hop must be slower than the one before it, so the average
            // speed decays by c < hop_e and the arc lengths shrink faster than
            // the hop times.
            let c = if compact {
                rng.range(0.56, 0.60)
            } else {
                rng.range(hop_e * 0.82, hop_e * 0.90)
            };
            let u1_ppf = u0_ppf * c;
            if u1_ppf > PACING.post_hop_max_ppf {
                continue;
            }
            if u0_ppf - u1_ppf < PACING.hop_speed_loss_min * u0_ppf - 1e-9 {
                continue;
            }
            let hop_distances: Vec<f64> = (0..k_hops)
                .map(|i| u0_ppf * c.powi(i as i32) * hop_times[i])
                .collect();
            let hop_exit = u0_ppf * c.powi(k_hops as i32 - 1);
            if hop_exit < 3.2 {
                continue;
            }
            let roll_v0 = hop_exit.min(8.0);
            let hop_dist_total: f64 = hop_distances.iter().sum();

            let roll_budget = tail_expected_s - drop_s - hop_total;
            let teetered = wants_teeter && roll_v0 >= 3.4 && roll_budget >= 1.15;

            let (main_s, main_dist, creep_s, creep_dist, teeter_s, teeter_dist, final_s) =
                if teetered {
                    let v_teeter = rng.range(
                        PACING.teeter_arrival_min_ppf,
                        PACING.teeter_arrival_max_ppf.min(roll_v0 * 0.85),
                    );
                    let teeter_dist =
                        rng.range(PACING.teeter_dist_min_ppf, PACING.teeter_dist_max_ppf);
                    let teeter_s = rng.range(PACING.teeter_min_ms, PACING.teeter_max_ms) / 1000.0;
                    let final_s = 2.0 * teeter_dist / v_teeter;
                    // Keep the deceleration long and the creep short: the ball
                    // reaches 2-3 pockets/s only just before the final fret.
                    let creep_s = rng.range(0.22, 0.38);
                    let main_s = roll_budget - teeter_s - final_s - creep_s;
                    if main_s < 0.52 {
                        continue;
                    }
                    let main_dist = 0.5 * (roll_v0 + v_teeter) * main_s;
                    let creep_dist = v_teeter * creep_s;
                    let total = hop_dist_total + main_dist + creep_dist + teeter_dist;
                    if !(PACING.d_pockets_min..=PACING.d_pockets_max).contains(&total) {
                        continue;
                    }
                    (
                        main_s,
                        main_dist,
                        creep_s,
                        creep_dist,
                        teeter_s,
                        teeter_dist,
                        final_s,
                    )
                } else {
                    // One smooth deceleration from the hop exit speed to zero
                    // exactly on the target, filling the available roll time.
                    let roll_s = roll_budget.clamp(1.0, 2.8);
                    let tail_s = drop_s + hop_total + roll_s;
                    if tail_s > tail_expected_s + 0.12 {
                        continue;
                    }
                    let md = 0.5 * roll_v0 * roll_s;
                    let total = hop_dist_total + md;
                    if !(PACING.d_pockets_min..=PACING.d_pockets_max).contains(&total) {
                        continue;
                    }
                    (roll_s, md, 0.0, 0.0, 0.0, 0.0, 0.0)
                };

            let roll_s = main_s + creep_s + teeter_s + final_s;
            let tail_s = drop_s + hop_total + roll_s;
            if tail_s > tail_expected_s + 0.12 {
                continue;
            }
            let extra_s = (tail_expected_s - tail_s).max(0.0);
            if extra_s > 0.12 {
                continue;
            }
            let tail_s = tail_s + extra_s;
            let track_s = settle_s - tail_s;
            if track_s < 1.6 {
                continue;
            }
            let stop = wheel_stop_s(settle_s);
            let brake_start = wheel_brake_start_s(wheel_v0, settle_s, track_s);
            if stop - brake_start < 0.2 {
                continue;
            }

            let mut track_choice = None;
            for _ in 0..160 {
                let w0 = if short_track {
                    rng.range(1.18, PACING.track_launch_max)
                } else {
                    rng.range(PACING.track_launch_min, PACING.track_launch_max)
                };
                let Some((revs, first, last)) = track_lap_metrics(w0, w_drop, track_s) else {
                    continue;
                };
                track_choice = Some((w0, revs, first, last));
                break;
            }
            let Some((w0, track_revs, first, last)) = track_choice else {
                continue;
            };

            let d_pockets = hop_dist_total + main_dist + creep_dist + teeter_dist;

            return Some(Schedule {
                drop_s,
                k_hops,
                hop_times,
                hop_distances,
                roll_main_s: main_s,
                roll_main_dist: main_dist,
                roll_creep_s: creep_s,
                roll_creep_dist: creep_dist,
                roll_final_s: final_s,
                roll_final_dist: teeter_dist,
                roll_v0_ppf: roll_v0,
                roll_decel: {
                    let v_end = if main_s > 1e-9 {
                        2.0 * main_dist / main_s - roll_v0
                    } else {
                        0.0
                    };
                    (roll_v0 - v_end) / main_s.max(1e-6)
                },
                teeter_s,
                teetered,
                extra_s,
                tail_s,
                track_s,
                t_touch: track_s + drop_s,
                u0_ppf,
                u1_ppf,
                w_touch,
                w_drop,
                w0,
                track_revs,
                first_lap_s: first,
                last_lap_s: last,
                d_pockets,
            });
        }
        None
    }

    fn hold_end_ms(&self) -> f64 {
        self.settle_ms as f64 + HOLD_ANIM_MS as f64
    }

    pub fn hold_end_ms_public(&self) -> f64 {
        self.hold_end_ms()
    }

    fn wheel_rot(&self, t_ms: f64) -> f64 {
        wheel_rot_formula(
            self.wheel_v0,
            self.settle_ms as f64 / 1000.0,
            self.track_s,
            t_ms / 1000.0,
        )
    }

    pub fn wheel_angle_at(&self, t_ms: f64) -> f64 {
        self.wheel_start + self.wheel_dir * TAU * self.wheel_rot(t_ms)
    }

    pub fn wheel_speed_rev_s(&self, t_ms: f64) -> f64 {
        wheel_speed_formula(
            self.wheel_v0,
            self.settle_ms as f64 / 1000.0,
            self.track_s,
            t_ms / 1000.0,
        )
    }

    #[allow(dead_code)]
    pub fn wheel_final_deg(&self) -> f64 {
        self.wheel_angle_at(self.hold_end_ms())
            .to_degrees()
            .rem_euclid(360.0)
    }

    fn track_revs_at(&self, t_ms: f64) -> f64 {
        track_revs_formula(
            self.track_w0,
            self.track_w_drop,
            self.track_s,
            t_ms / 1000.0,
        )
    }

    #[allow(dead_code)]
    pub fn track_speed_rev_s(&self, t_ms: f64) -> f64 {
        track_speed_formula(
            self.track_w0,
            self.track_w_drop,
            self.track_s,
            t_ms / 1000.0,
        )
    }

    fn drop_u(&self, t_ms: f64) -> f64 {
        ((t_ms - self.track_s * 1000.0) / self.drop_ms).clamp(0.0, 1.0)
    }

    #[allow(dead_code)]
    pub fn drop_speed_rev_s(&self, t_ms: f64) -> f64 {
        let u = self.drop_u(t_ms);
        let mut v = self.track_w_drop * (1.0 + (self.drop_base_ratio - 1.0) * u);
        for h in &self.drop_hits {
            if u >= h.u {
                v *= h.factor;
            }
        }
        v
    }

    pub fn drop_angle_revs_at(&self, t_ms: f64) -> f64 {
        let u = self.drop_u(t_ms);
        let idx = (u * (self.drop_cum.len() - 1) as f64).round() as usize;
        self.drop_cum[idx.min(self.drop_cum.len() - 1)]
    }

    fn rel_unwrapped_at(&self, t_ms: f64) -> f64 {
        if t_ms <= self.t_touch_ms {
            return self.touchdown_rel;
        }
        if t_ms >= self.settle_ms as f64 {
            return self.target_angle;
        }
        for seg in &self.rel_segments {
            if t_ms <= seg.end_ms {
                let u =
                    ((t_ms - seg.start_ms) / (seg.end_ms - seg.start_ms).max(1e-9)).clamp(0.0, 1.0);
                return seg.rel0 + (seg.rel1 - seg.rel0) * u;
            }
        }
        self.target_angle
    }

    pub fn ball_rel_at(&self, t_ms: f64) -> f64 {
        if t_ms <= self.t_touch_ms {
            self.ball_abs_at(t_ms) - self.wheel_angle_at(t_ms)
        } else {
            self.rel_unwrapped_at(t_ms)
        }
    }

    pub fn ball_abs_at(&self, t_ms: f64) -> f64 {
        if t_ms <= self.track_leave_ms as f64 {
            self.track_start_abs + self.ball_dir * TAU * self.track_revs_at(t_ms)
        } else if t_ms < self.t_touch_ms {
            self.track_start_abs
                + self.ball_dir * TAU * self.track_revs
                + self.ball_dir * TAU * self.drop_angle_revs_at(t_ms)
        } else {
            self.wheel_angle_at(t_ms) + self.rel_unwrapped_at(t_ms)
        }
    }

    pub fn ball_radius_at(&self, t_ms: f64, _track_r: f64, _rest_r: f64) -> f64 {
        if t_ms <= self.track_leave_ms as f64 {
            return TRACK_R;
        }
        if t_ms < self.t_touch_ms {
            let u = self.drop_u(t_ms);
            let base = TRACK_R - (TRACK_R - TOUCHDOWN_R) * smoothstep(0.05, 0.98, u);
            let wobble = 1.6 * (u * (1.0 - u) * 4.0).clamp(0.0, 1.0) * (TAU * 3.0 * u + 0.7).sin();
            return base + wobble;
        }
        if t_ms >= self.settle_ms as f64 {
            return REST_R;
        }
        for seg in &self.rel_segments {
            if t_ms <= seg.end_ms {
                let u =
                    ((t_ms - seg.start_ms) / (seg.end_ms - seg.start_ms).max(1e-9)).clamp(0.0, 1.0);
                return match seg.kind {
                    Phase::Hop => REST_R + seg.radial_amp * (std::f64::consts::PI * u).sin(),
                    Phase::Roll => {
                        let slot = TAU / self.layout.pockets().len() as f64;
                        let rem = ((self.target_angle - self.rel_unwrapped_at(t_ms))
                            / (self.rel_dir * slot))
                            .max(0.0);
                        let mut base = if seg.radial_amp < 0.0 {
                            // Forward fall from the final fret onto the pocket:
                            // radius follows the remaining distance, not time.
                            let frac = (rem / self.teeter_dist.max(1e-6)).clamp(0.0, 1.0);
                            REST_R + 6.6 * frac
                        } else if self.teetered && rem < self.teeter_dist + 0.20 {
                            // Climb onto the fret over the last 0.20 pocket.
                            let climb = 1.0 - ((rem - self.teeter_dist) / 0.20).clamp(0.0, 1.0);
                            REST_R + 6.6 * smooth01(climb)
                        } else {
                            REST_R
                        };
                        if !self.teetered {
                            let drop_start = self.settle_ms as f64 - 140.0;
                            if t_ms >= drop_start {
                                let u = ((t_ms - drop_start) / 140.0).clamp(0.0, 1.0);
                                base = if u < 0.35 {
                                    REST_R + 2.6 * smooth01(u / 0.35)
                                } else if u < 0.72 {
                                    REST_R + 2.6 * (1.0 - smooth01((u - 0.35) / 0.37))
                                } else {
                                    REST_R + (std::f64::consts::PI * (u - 0.72) / 0.28).sin()
                                };
                            } else if let Some(tick) = self
                                .fret_ticks
                                .iter()
                                .find(|t| t_ms >= t.start_ms && t_ms <= t.end_ms)
                            {
                                let u = ((t_ms - tick.start_ms)
                                    / (tick.end_ms - tick.start_ms).max(1e-9))
                                .clamp(0.0, 1.0);
                                base += 3.0 * (std::f64::consts::PI * u).sin();
                            }
                        }
                        base
                    }
                    Phase::Teeter => REST_R + 6.6,
                    Phase::Jiggle => REST_R + seg.radial_amp * (1.0 - u) * (TAU * 3.0 * u).sin(),
                    _ => REST_R,
                };
            }
        }
        REST_R
    }

    pub fn ball_scale_at(&self, t_ms: f64) -> f64 {
        if t_ms < self.t_touch_ms || t_ms >= self.settle_ms as f64 {
            return 1.0;
        }
        for seg in &self.rel_segments {
            if t_ms <= seg.end_ms {
                let u =
                    ((t_ms - seg.start_ms) / (seg.end_ms - seg.start_ms).max(1e-9)).clamp(0.0, 1.0);
                return match seg.kind {
                    Phase::Hop => 1.0 + 0.20 * (std::f64::consts::PI * u).sin(),
                    Phase::Roll => {
                        if let Some(tick) = self
                            .fret_ticks
                            .iter()
                            .find(|t| t_ms >= t.start_ms && t_ms <= t.end_ms)
                        {
                            let tu = ((t_ms - tick.start_ms)
                                / (tick.end_ms - tick.start_ms).max(1e-9))
                            .clamp(0.0, 1.0);
                            1.0 + 0.06 * (std::f64::consts::PI * tu).sin()
                        } else {
                            1.0
                        }
                    }
                    _ => 1.0,
                };
            }
        }
        1.0
    }

    pub fn phase_at(&self, t_ms: f64) -> Phase {
        if t_ms < self.track_leave_ms as f64 {
            Phase::Track
        } else if t_ms < self.t_touch_ms {
            Phase::Drop
        } else if t_ms >= self.settle_ms as f64 {
            Phase::Rest
        } else {
            for seg in &self.rel_segments {
                if t_ms <= seg.end_ms {
                    return seg.kind;
                }
            }
            Phase::Rest
        }
    }

    #[allow(dead_code)]
    pub fn touchdown_ms(&self) -> f64 {
        self.t_touch_ms
    }

    /// Shared pocket-pop / badge-scale / dim start.
    pub fn reveal_start_ms(&self) -> f64 {
        self.settle_ms as f64 + PACING.reveal_start_ms
    }

    /// One ease-out-back curve for the pocket pop and badge scale-in.  The
    /// peak is about 1.16, so the badge overshoots its final radius by ~8%.
    pub fn reveal_progress(&self, t_ms: f64) -> f64 {
        let start = self.reveal_start_ms();
        if t_ms < start {
            return 0.0;
        }
        let u = ((t_ms - start) / PACING.reveal_duration_ms).clamp(0.0, 1.0);
        let c1 = 2.25;
        let c3 = c1 + 1.0;
        let v = u - 1.0;
        1.0 + c3 * v * v * v + c1 * v * v
    }

    /// Plain cubic ease-out over the same window; no overshoot.
    pub fn dim_progress(&self, t_ms: f64) -> f64 {
        let start = self.reveal_start_ms();
        if t_ms < start {
            return 0.0;
        }
        let u = ((t_ms - start) / PACING.reveal_duration_ms).clamp(0.0, 1.0);
        1.0 - (1.0 - u).powi(3)
    }

    /// Opaque chip scale: 0 before the shared start, then 0.5 -> 1.0.  The
    /// shared overshoot gives a ~1.08 peak.
    pub fn badge_scale(&self, t_ms: f64) -> f64 {
        if t_ms < self.reveal_start_ms() {
            0.0
        } else {
            0.5 + 0.5 * self.reveal_progress(t_ms)
        }
    }

    pub fn sparkle_alpha(&self, t_ms: f64) -> f64 {
        let start = self.reveal_start_ms() + 140.0;
        smoothstep(start, start + 160.0, t_ms)
    }

    pub fn hop_total_ms(&self) -> f64 {
        self.rel_segments
            .iter()
            .filter(|s| s.kind == Phase::Hop)
            .map(|s| s.end_ms - s.start_ms)
            .sum()
    }

    pub fn hop_first_ms(&self) -> f64 {
        self.rel_segments
            .iter()
            .find(|s| s.kind == Phase::Hop)
            .map(|s| s.end_ms - s.start_ms)
            .unwrap_or(0.0)
    }

    pub fn final_rel_error_deg(&self) -> f64 {
        wrap(self.ball_rel_at(self.settle_ms as f64) - self.target_angle)
            .to_degrees()
            .abs()
    }

    pub fn end_at_error_deg(&self) -> f64 {
        wrap(
            self.wheel_angle_at(self.hold_end_ms())
                + self.target_angle
                + std::f64::consts::FRAC_PI_2,
        )
        .to_degrees()
        .abs()
    }

    pub fn metrics_line(&self) -> String {
        let hop_total_ms: f64 = self
            .rel_segments
            .iter()
            .filter(|s| s.kind == Phase::Hop)
            .map(|s| s.end_ms - s.start_ms)
            .sum();
        let hop_first_ms = self
            .rel_segments
            .iter()
            .find(|s| s.kind == Phase::Hop)
            .map(|s| s.end_ms - s.start_ms)
            .unwrap_or(0.0);
        format!(
            "METRICS end_at={} spin_ms={} tail_ms={:.0} tail_expected_ms={:.0} track_ms={:.0} track_revs={:.4} w0={:.4} w_drop={:.4} first_lap_ms={:.1} last_lap_ms={:.1} wheel_v0={:.4} wheel_stop_ms={:.0} wheel_brake_start_ms={:.0} wheel_end_rev_s={:.4} drop_ms={:.0} drop_rise={:.3} u0_ppf={:.2} u1_ppf={:.2} hops={} hop_ms={:.0} hop_first_ms={:.0} roll_ms={:.0} roll_v0_ppf={:.2} roll_decel={:.2} last800_ppf={:.2} last3_ms={:.0} teeter_ms={:.0} teetered={} d_pockets={:.2} last600_pockets={:.2} last_hop_pockets={:.2} rel_error_deg={:.6} end_at_error_deg={:.6}",
            self.end_at.name(),
            self.settle_ms,
            self.after_s * 1000.0,
            self.tail_expected_ms,
            self.track_s * 1000.0,
            self.track_revs,
            self.track_w0,
            self.track_w_drop,
            self.first_lap_ms,
            self.last_lap_ms,
            self.wheel_v0,
            self.wheel_stop_ms,
            self.wheel_brake_start_ms,
            self.wheel_speed_rev_s(self.settle_ms as f64 + HOLD_MS as f64),
            self.drop_ms,
            self.drop_rise,
            self.u0,
            self.u1,
            self.hop_count,
            hop_total_ms,
            hop_first_ms,
            self.roll_s * 1000.0,
            self.roll_v0_ppf,
            self.roll_decel,
            self.roll_last800_ppf,
            self.last3_ms,
            self.teeter_ms,
            if self.teetered { 1 } else { 0 },
            self.d_pockets,
            self.last600_pockets,
            self.last_hop_pockets,
            self.final_rel_error_deg(),
            self.end_at_error_deg(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeline_delays_match_duration() {
        for fps in ALLOWED_FPS {
            for spin in [4000u32, 5000, 7000, 9500] {
                let t = Timeline::new(spin, fps).unwrap();
                assert_eq!(t.settle_ms, spin);
                assert_eq!(t.duration_ms, spin + HOLD_MS);
                assert_eq!(
                    t.delays_cs.iter().map(|&v| v as u32).sum::<u32>() * 10,
                    t.duration_ms
                );
                assert_eq!(t.frame_times_ms.len(), t.delays_cs.len());
                assert!(t.frame_times_ms.windows(2).all(|w| w[0] < w[1]));
            }
        }
    }

    #[test]
    fn fret_tick_matrix() {
        let mut plans = 0usize;
        let mut peaks_total = 0usize;
        for layout in [Layout::European, Layout::American] {
            for seed in 0..20u64 {
                for &pocket in layout.pockets() {
                    let plan = SpinPlan::new(layout, pocket, 7000, seed * 7919 + 31, EndAt::Random);
                    let start = plan.touchdown_ms();
                    let mut prev = plan.ball_radius_at(start, 183.0, REST_R);
                    let mut prev2 = prev;
                    let mut peaks = 0usize;
                    let mut t = start + 4.0;
                    while t <= plan.settle_ms as f64 {
                        let r = plan.ball_radius_at(t, 183.0, REST_R);
                        if prev > prev2 && prev >= r && prev > REST_R + 1.8 {
                            peaks += 1;
                        }
                        prev2 = prev;
                        prev = r;
                        t += 4.0;
                    }
                    assert!(
                        peaks + 1 >= plan.fret_ticks.len(),
                        "ticks {} peaks {} layout {} pocket {} seed {}",
                        plan.fret_ticks.len(),
                        peaks,
                        layout.name(),
                        pocket,
                        seed
                    );
                    assert!(plan.final_rel_error_deg() < 0.1);
                    plans += 1;
                    peaks_total += peaks;
                }
            }
        }
        println!("fret tick matrix: {plans} plans, {peaks_total} radial bumps");
        assert_eq!(plans, 1500);
    }

    #[test]
    fn spin_spec_range() {
        let mut rng = Rng::new(1);
        let mut min = u32::MAX;
        let mut max = 0u32;
        let mut sum = 0u64;
        for _ in 0..2000 {
            let v = SpinSpec::Random.choose(&mut rng);
            min = min.min(v);
            max = max.max(v);
            sum += v as u64;
        }
        assert_eq!(min, SPIN_MIN_MS);
        assert_eq!(max, SPIN_MAX_MS);
        let mean = (sum / 2000) as u32;
        println!("spin-length distribution (2000 seeds): min={min} max={max} mean={mean} ms");
        assert!((6300..=7200).contains(&mean), "mean {mean}");
    }

    #[test]
    fn every_spin_length_has_a_schedule() {
        let mut count = 0usize;
        for layout in [Layout::European, Layout::American] {
            let pockets = layout.pockets();
            for seed in 0..20u64 {
                for spin in (SPIN_MIN_MS..=SPIN_MAX_MS).step_by(10) {
                    for pocket in [pockets[0], pockets[pockets.len() / 2]] {
                        let plan =
                            SpinPlan::new(layout, pocket, spin, seed * 131 + 29, EndAt::Random);
                        assert!(plan.final_rel_error_deg() < 0.1);
                        count += 1;
                    }
                }
            }
        }
        println!("spin-length sweep: {count} plans across every 10 ms");
        assert_eq!(count, 2 * 20 * 551 * 2);
    }

    #[test]
    fn top_option_ends_at_twelve_oclock() {
        for layout in [Layout::European, Layout::American] {
            for seed in 0..40u64 {
                for &pocket in layout.pockets() {
                    let plan = SpinPlan::new(layout, pocket, 7000, seed * 31 + 5, EndAt::Top);
                    assert!(plan.end_at_error_deg() < 0.1, "{}", plan.end_at_error_deg());
                    let final_ball = (plan.wheel_angle_at(plan.hold_end_ms_public())
                        + plan.target_angle)
                        .to_degrees()
                        .rem_euclid(360.0);
                    assert!((final_ball - 270.0).abs() < 0.1, "final ball {final_ball}");
                }
            }
        }
    }

    #[test]
    fn spin_spec_parses_fixed_and_range() {
        assert_eq!(SpinSpec::parse("4000").unwrap(), SpinSpec::Fixed(4000));
        assert_eq!(
            SpinSpec::parse("4000:9500").unwrap(),
            SpinSpec::Range(4000, 9500)
        );
        assert!(SpinSpec::parse("3999").is_err());
        assert!(SpinSpec::parse("9501").is_err());
        assert!(SpinSpec::parse("6000:5000").is_err());
    }

    #[test]
    fn plans_satisfy_physics_ranges() {
        let mut count = 0usize;
        let mut teetered = 0usize;
        for layout in [Layout::European, Layout::American] {
            for seed in 0..20u64 {
                for spin in [4000u32, 4750, 5500, 6250, 7000, 7750, 8500, 9000, 9500] {
                    for &pocket in layout.pockets() {
                        let plan =
                            SpinPlan::new(layout, pocket, spin, seed * 7919 + 17, EndAt::Random);
                        let slot = TAU / layout.pockets().len() as f64;
                        assert!((1.0..=1.3).contains(&plan.track_w0));
                        assert!((0.55..=0.70).contains(&plan.track_w_drop));
                        assert!(
                            (1.5..=10.0).contains(&plan.track_revs),
                            "revs {} track_s {}",
                            plan.track_revs,
                            plan.track_s
                        );
                        assert!(plan.first_lap_ms >= 750.0, "first {}", plan.first_lap_ms);
                        let last_min = if plan.track_s < 1.95 { 1150.0 } else { 1400.0 };
                        assert!(
                            (last_min..=1800.0).contains(&plan.last_lap_ms),
                            "last {} track_s {}",
                            plan.last_lap_ms,
                            plan.track_s
                        );
                        assert!((0.70..=1.0).contains(&(plan.drop_ms / 1000.0)));
                        assert!(
                            (1.0..=1.15).contains(&plan.drop_rise),
                            "rise {}",
                            plan.drop_rise
                        );
                        assert!((15.0..=40.0).contains(&plan.u0), "u0 {}", plan.u0);
                        assert!(plan.u1 <= 26.0);
                        assert!(plan.u1 <= plan.u0 * (1.0 - 0.35) + 1e-9);
                        assert!(
                            (8.0..=20.0).contains(&plan.d_pockets),
                            "d {}",
                            plan.d_pockets
                        );
                        assert!((4..=6).contains(&plan.hop_count));
                        assert!(
                            (0.999..=2.81).contains(&plan.roll_s),
                            "roll {}",
                            plan.roll_s
                        );
                        assert!(
                            (3.19..=8.1).contains(&plan.roll_v0_ppf),
                            "roll v0 {}",
                            plan.roll_v0_ppf
                        );
                        assert!(
                            (0.9..=8.5).contains(&plan.roll_decel),
                            "decel {}",
                            plan.roll_decel
                        );
                        assert!(
                            plan.roll_last800_ppf <= 8.25,
                            "last800 {}",
                            plan.roll_last800_ppf
                        );
                        assert!(plan.last3_ms >= 600.0, "last3 {}", plan.last3_ms);
                        assert!(plan.last_hop_pockets <= 1.0 + 1e-9);
                        let expected_tail = tail_target_ms(spin);
                        assert!(
                            (plan.after_s * 1000.0 - expected_tail).abs() <= 120.0,
                            "tail {} expected {}",
                            plan.after_s * 1000.0,
                            expected_tail
                        );
                        if plan.teetered {
                            teetered += 1;
                            assert!((250.0..=450.0).contains(&plan.teeter_ms));
                        }
                        assert!(plan.final_rel_error_deg() < 0.1);
                        assert!((0.08..=0.13).contains(&plan.wheel_v0));
                        assert_eq!(
                            plan.wheel_stop_ms,
                            plan.settle_ms as f64 - PACING.wheel_stop_offset_ms
                        );
                        assert!(plan.wheel_stop_ms - plan.wheel_brake_start_ms >= 190.0);
                        assert!(
                            plan.wheel_brake_start_ms + 1.0 >= plan.track_s * 1000.0,
                            "brake starts before drop"
                        );
                        assert!(plan.wheel_speed_rev_s(0.0) > 0.0);
                        assert!(
                            plan.wheel_speed_rev_s(plan.wheel_brake_start_ms)
                                <= plan.wheel_v0 + 1e-9
                        );
                        assert!(plan.wheel_speed_rev_s(plan.wheel_stop_ms) < 1e-9);
                        assert!(
                            (plan.wheel_angle_at(plan.wheel_stop_ms)
                                - plan.wheel_angle_at(plan.settle_ms as f64 + 1500.0))
                            .to_degrees()
                            .abs()
                                < 0.05
                        );
                        assert!((2..=3).contains(&plan.drop_hits.len()));
                        for hit in &plan.drop_hits {
                            assert!((0.42..=0.72).contains(&hit.u));
                            assert!((0.80..=1.20).contains(&hit.factor));
                        }
                        assert!(plan.drop_rise <= PACING.drop_rise_max + 1e-9);
                        let hops: Vec<&RelSegment> = plan
                            .rel_segments
                            .iter()
                            .filter(|s| s.kind == Phase::Hop)
                            .collect();
                        assert_eq!(hops.len(), plan.hop_count);
                        let first_hop_s = (hops[0].end_ms - hops[0].start_ms) / 1000.0;
                        assert!(
                            (0.299..=0.421).contains(&first_hop_s),
                            "first hop {first_hop_s}"
                        );
                        let mut prev_hop_speed = f64::INFINITY;
                        for (i, seg) in hops.iter().enumerate() {
                            let dt = (seg.end_ms - seg.start_ms) / 1000.0;
                            let speed = (seg.rel1 - seg.rel0).abs() / slot / dt;
                            if i == 0 {
                                assert!(speed <= PACING.touchdown_rel_max_ppf + 1e-6);
                            } else {
                                assert!(speed <= PACING.post_hop_max_ppf + 1e-6);
                                assert!(
                                    speed <= prev_hop_speed * (1.0 - 0.35) + 1e-6,
                                    "hop loss {prev_hop_speed} -> {speed}"
                                );
                            }
                            let mid = 0.5 * (seg.start_ms + seg.end_ms);
                            assert!((plan.ball_scale_at(mid) - 1.2).abs() < 1e-6);
                            if i > 0 {
                                let ratio = (seg.end_ms - seg.start_ms)
                                    / (hops[i - 1].end_ms - hops[i - 1].start_ms);
                                assert!((0.54..=0.66).contains(&ratio), "hop flight ratio {ratio}");
                            }
                            prev_hop_speed = speed;
                        }
                        let teeters: Vec<&RelSegment> = plan
                            .rel_segments
                            .iter()
                            .filter(|s| s.kind == Phase::Teeter)
                            .collect();
                        if plan.teetered {
                            assert_eq!(teeters.len(), 1);
                            let t = teeters[0];
                            assert!((0.250..=0.450).contains(&((t.end_ms - t.start_ms) / 1000.0)));
                            assert!((t.rel1 - t.rel0).abs() < 1e-9);
                            let pos = plan
                                .rel_segments
                                .iter()
                                .position(|s| s.kind == Phase::Teeter)
                                .unwrap();
                            let fall = plan.rel_segments[pos + 1..]
                                .iter()
                                .filter(|s| s.kind == Phase::Roll)
                                .map(|s| (s.rel1 - s.rel0).abs())
                                .sum::<f64>()
                                / slot;
                            assert!((0.44..=0.56).contains(&fall), "teeter fall {fall}");
                            let mid = 0.5 * (t.start_ms + t.end_ms);
                            let rr = plan.ball_radius_at(mid, 183.0, 125.0);
                            assert!((131.0..=133.0).contains(&rr), "teeter radius {rr}");
                        } else {
                            assert!(teeters.is_empty());
                        }
                        let mut prev_roll = f64::INFINITY;
                        let mut in_roll = false;
                        for seg in &plan.rel_segments {
                            if seg.kind == Phase::Roll {
                                let dt = (seg.end_ms - seg.start_ms) / 1000.0;
                                let speed = (seg.rel1 - seg.rel0).abs() / slot / dt;
                                if in_roll {
                                    assert!(
                                        speed <= prev_roll + 1e-3,
                                        "roll speed increased {prev_roll} -> {speed}"
                                    );
                                }
                                assert!(speed <= PACING.roll_v_max_ppf + 1e-6);
                                prev_roll = speed;
                                in_roll = true;
                            } else {
                                in_roll = false;
                            }
                            assert!((seg.rel1 - seg.rel0) * plan.rel_dir >= -1e-9);
                        }
                        assert!(plan.last600_pockets <= 2.0 + 1e-9);
                        let t_touch = plan.touchdown_ms();
                        let mut speeds = Vec::new();
                        let mut tt = t_touch;
                        while tt + 100.0 <= plan.settle_ms as f64 + 0.01 {
                            let a = plan.ball_rel_at(tt);
                            let b = plan.ball_rel_at(tt + 100.0);
                            speeds.push((tt, (b - a).abs() / slot / 0.1));
                            tt += 100.0;
                        }
                        let teeter_range = teeters.first().map(|t| (t.start_ms, t.end_ms));
                        let mut below3 = false;
                        let mut max_rise = 0.0f64;
                        for w in speeds.windows(2) {
                            let prev = w[0].1;
                            let cur = w[1].1;
                            if prev < 3.0 {
                                below3 = true;
                            }
                            if below3 {
                                assert!(cur <= 3.05, "restart speed {prev} -> {cur}");
                            }
                            let overlaps_teeter = teeter_range
                                .map(|(s0, s1)| w[0].0 <= s1 + 200.0 && w[1].0 + 100.0 >= s0)
                                .unwrap_or(false);
                            if !overlaps_teeter && prev > 1e-6 {
                                max_rise = max_rise.max((cur - prev) / prev);
                            }
                        }
                        if max_rise > 0.05 + 1e-6 {
                            let mut worst = (0.0f64, 0.0f64, 0.0f64);
                            for w in speeds.windows(2) {
                                let overlaps_teeter = teeter_range
                                    .map(|(s0, s1)| w[0].0 <= s1 + 200.0 && w[1].0 + 100.0 >= s0)
                                    .unwrap_or(false);
                                if overlaps_teeter || w[0].1 <= 1e-6 {
                                    continue;
                                }
                                let r = (w[1].1 - w[0].1) / w[0].1;
                                if r > worst.0 {
                                    worst = (r, w[0].0, w[0].1);
                                }
                            }
                            panic!(
                                "roll reaccelerated by {:.1}% at {:.0}ms ({:.2} -> next), teeter={}",
                                max_rise * 100.0,
                                worst.1,
                                worst.2,
                                plan.teetered
                            );
                        }
                        let hold_end = plan.settle_ms as f64 + HOLD_MS as f64;
                        let mut prev_speed = plan.wheel_speed_rev_s(0.0);
                        for i in 1..=200 {
                            let t = hold_end * i as f64 / 200.0;
                            let v = plan.wheel_speed_rev_s(t);
                            assert!(v <= prev_speed + 1e-9, "wheel speed rose");
                            prev_speed = v;
                        }
                        assert!(plan.wheel_speed_rev_s(hold_end) < 1e-9);
                        assert!(
                            (plan.wheel_angle_at(hold_end) - plan.wheel_angle_at(hold_end + 300.0))
                                .abs()
                                < 1e-9
                        );
                        let eps = 0.5;
                        let before_stop = plan.wheel_speed_rev_s(plan.wheel_stop_ms - eps);
                        let at_stop = plan.wheel_speed_rev_s(plan.wheel_stop_ms);
                        assert!((before_stop - at_stop).abs() <= plan.wheel_v0 * 0.01);
                        let s0 = plan.settle_ms as f64;
                        assert_eq!(plan.reveal_progress(s0 + 299.0), 0.0);
                        assert!(plan.reveal_progress(s0 + 320.0) > 0.0);
                        assert!(plan.reveal_progress(s0 + 450.0) > 1.1);
                        assert!((plan.reveal_progress(s0 + 580.0) - 1.0).abs() < 1e-9);
                        assert_eq!(plan.badge_scale(s0 + 299.0), 0.0);
                        assert!((plan.badge_scale(s0 + 580.0) - 1.0).abs() < 1e-9);
                        let abs0 = plan.ball_abs_at(10.0) - plan.ball_abs_at(0.0);
                        assert!(abs0 > 0.0, "ball must travel clockwise");
                        assert!(
                            plan.wheel_angle_at(10.0) < plan.wheel_angle_at(0.0),
                            "wheel must travel counter-clockwise"
                        );
                        assert!((plan.track_speed_rev_s(0.0) - plan.track_w0).abs() < 1e-9);
                        assert!(
                            (plan.track_speed_rev_s(plan.track_s * 1000.0) - plan.track_w_drop)
                                .abs()
                                < 1e-9
                        );
                        assert!(
                            plan.track_speed_rev_s(plan.track_s * 250.0)
                                <= 0.92 * plan.track_w0 + 1e-9
                        );
                        let mut prev = plan.track_speed_rev_s(0.0);
                        for i in 1..=160 {
                            let t = plan.track_s * i as f64 / 160.0 * 1000.0;
                            let v = plan.track_speed_rev_s(t);
                            assert!(v <= prev + 1e-9, "track speed not decreasing");
                            prev = v;
                        }
                        let mut max_cliff = 0.0f64;
                        for i in 0..=80 {
                            let t = plan.track_s * i as f64 / 80.0;
                            let dt = (PACING.track_cliff_window_s).min(plan.track_s - t);
                            if dt <= 0.0 {
                                continue;
                            }
                            let a = plan.track_speed_rev_s(t * 1000.0);
                            let b = plan.track_speed_rev_s((t + dt) * 1000.0);
                            max_cliff = max_cliff.max(a - b);
                        }
                        assert!(
                            max_cliff <= PACING.track_cliff_frac * plan.track_w0 + 1e-9,
                            "250 ms cliff {max_cliff}"
                        );
                        let mut min_decay = 1.0f64;
                        if plan.track_s >= 1.0 {
                            for i in 0..=40 {
                                let t = (plan.track_s - 1.0) * i as f64 / 40.0;
                                let a = plan.track_speed_rev_s(t * 1000.0);
                                let b = plan.track_speed_rev_s((t + 1.0) * 1000.0);
                                min_decay = min_decay.min((a - b) / a);
                            }
                        }
                        assert!(
                            plan.track_s < 1.0 || min_decay >= PACING.track_decay_min - 1e-9,
                            "1 s decay {min_decay}"
                        );
                        let rel_settle = plan.ball_rel_at(plan.settle_ms as f64);
                        for dt in [0.0, 300.0, 600.0, 1200.0] {
                            let rel = plan.ball_rel_at(plan.settle_ms as f64 + dt);
                            assert!((rel - plan.target_angle).abs() < 1e-6);
                        }
                        assert!((rel_settle - plan.target_angle).abs() < 1e-6);
                        let mut prev_rel = plan.ball_rel_at(plan.touchdown_ms());
                        for i in 1..=200 {
                            let t = plan.touchdown_ms()
                                + (plan.settle_ms as f64 - plan.touchdown_ms()) * i as f64 / 200.0;
                            let rel = plan.ball_rel_at(t);
                            assert!(
                                (rel - prev_rel) * plan.rel_dir >= -1e-6,
                                "wheel-frame motion reversed"
                            );
                            prev_rel = rel;
                        }
                        count += 1;
                    }
                }
            }
        }
        let ratio = teetered as f64 / count as f64;
        println!(
            "physics matrix: {count} plans passed; teeter ratio {:.1}%",
            ratio * 100.0
        );
        assert!((0.30..=0.50).contains(&ratio), "teeter ratio {ratio}");
    }
}
