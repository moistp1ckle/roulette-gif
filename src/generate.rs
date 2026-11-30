use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[cfg(feature = "bake")]
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::anim::{EndAt, SpinPlan, SpinSpec, Timeline, HOLD_MS};
use crate::assets::{assets, Geometry};
use crate::gifenc::{encode_gif, EncodeStats};
use crate::render::Renderer;
use crate::rng::{mix_seed, Rng};
#[cfg(feature = "webp")]
use crate::webpenc::encode_webp_segmented;
use crate::wheel::{Layout, Pocket};

static UNIQUE: AtomicU64 = AtomicU64::new(0);
static TEMP_PROTECTED: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);
const MAX_CACHE_VARIANTS: u32 = 32;
// Bump when the baked art or physics changes so old caches cannot be served.
pub const CACHE_ART_VERSION: &str = "art13";
const TARGET_BYTES: usize = 4_000_000;
const HARD_FAIL_BYTES: usize = 6_000_000;
const SPIN_LEN_SALT: u64 = 0x5350_494e_5f330001;

#[derive(Debug)]
pub struct AppError {
    pub msg: String,
    pub code: i32,
}

impl AppError {
    pub fn usage(msg: impl Into<String>) -> Self {
        Self {
            msg: msg.into(),
            code: 2,
        }
    }
    pub fn runtime(msg: impl Into<String>) -> Self {
        Self {
            msg: msg.into(),
            code: 1,
        }
    }
}

impl<T: Into<String>> From<T> for AppError {
    fn from(v: T) -> Self {
        Self::runtime(v.into())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Webp,
    Gif,
}

impl Format {
    pub fn name(self) -> &'static str {
        match self {
            Format::Webp => "webp",
            Format::Gif => "gif",
        }
    }
    pub fn ext(self) -> &'static str {
        match self {
            Format::Webp => "webp",
            Format::Gif => "gif",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebpMode {
    Lossless,
    Near,
    Lossy,
}

impl WebpMode {
    pub fn name(self) -> &'static str {
        match self {
            WebpMode::Lossless => "lossless",
            WebpMode::Near => "near",
            WebpMode::Lossy => "lossy",
        }
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct PhaseTimings {
    pub startup_ms: f64,
    pub sim_ms: f64,
    pub render_ms: f64,
    pub quantize_ms: f64,
    pub diff_ms: f64,
    pub lzw_ms: f64,
    pub container_ms: f64,
    pub write_ms: f64,
    pub still_ms: f64,
    pub total_ms: f64,
}

#[derive(Clone, Debug)]
pub struct GenOptions {
    pub pocket: Pocket,
    pub tmp_ttl: u64,
    pub allowed_dir: Option<PathBuf>,
    pub layout: Layout,
    pub fps: u32,
    pub spin: SpinSpec,
    pub end_at: EndAt,
    pub trace: Option<PathBuf>,
    pub still_out: Option<PathBuf>,
    pub no_still: bool,
    pub out: Option<PathBuf>,
    pub seed: Option<u64>,
    pub loop_forever: bool,
    pub cache_dir: Option<PathBuf>,
    pub no_cache: bool,
    pub verbose: bool,
    pub variant: Option<u32>,
    pub format: Format,
    pub webp_mode: Option<WebpMode>,
    pub quality: Option<u8>,
    pub timings: bool,
}

#[derive(Debug, Serialize)]
pub struct GenResponse {
    pub ok: bool,
    pub path: String,
    pub still_path: Option<String>,
    pub number: serde_json::Value,
    pub color: &'static str,
    pub duration_ms: u32,
    pub settle_ms: u32,
    pub frames: usize,
    pub width: u32,
    pub height: u32,
    pub size_bytes: u64,
    pub gen_ms: u64,
    pub cached: bool,
    pub format: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timings: Option<PhaseTimings>,
}

#[derive(Debug, Serialize)]
pub struct ErrorResponse {
    pub ok: bool,
    pub error: String,
}

#[derive(Serialize, Deserialize)]
struct CacheMeta {
    frames: usize,
    settle_ms: u32,
    duration_ms: u32,
    width: u32,
    height: u32,
}

#[derive(Serialize)]
struct TraceFrame {
    frame: usize,
    t_ms: u32,
    wheel_deg: f64,
    ball_deg: f64,
    ball_wheel_deg: f64,
    radius: f64,
    scale: f64,
    phase: &'static str,
    delay_cs: u16,
}

#[derive(Serialize)]
struct TraceFile {
    ok: bool,
    number: serde_json::Value,
    layout: &'static str,
    end_at: &'static str,
    seed: u64,
    variant: u32,
    fps: u32,
    spin_spec: String,
    settle_ms: u32,
    duration_ms: u32,
    hold_ms: u32,
    wheel_dir: f64,
    target_deg: f64,
    metrics: serde_json::Value,
    frames: Vec<TraceFrame>,
}

fn now_nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
}

fn unique_suffix() -> String {
    let n = now_nanos() as u64
        ^ ((std::process::id() as u64) << 32)
        ^ UNIQUE.fetch_add(1, Ordering::Relaxed);
    format!("{:016x}", mix_seed(n, 0x9e37_79b9_7f4a_7c15))
}

fn absolute(path: PathBuf) -> Result<PathBuf, AppError> {
    std::path::absolute(&path).map_err(|e| AppError::runtime(format!("bad path {path:?}: {e}")))
}

fn lexical_normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        use std::path::Component;
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn canonicalize_lenient(path: &Path) -> Result<PathBuf, AppError> {
    let abs = lexical_normalize(&absolute(path.to_path_buf())?);
    let mut probe = abs.clone();
    let mut missing = Vec::new();
    while !probe.exists() {
        let Some(name) = probe.file_name().map(|s| s.to_os_string()) else {
            break;
        };
        missing.push(name);
        let Some(parent) = probe.parent() else { break };
        probe = parent.to_path_buf();
    }
    let mut base = fs::canonicalize(&probe)
        .map_err(|e| AppError::runtime(format!("cannot canonicalize {probe:?}: {e}")))?;
    for name in missing.iter().rev() {
        base.push(name);
    }
    Ok(base)
}

fn validate_allowed(opts: &GenOptions) -> Result<(), AppError> {
    let Some(allowed) = &opts.allowed_dir else {
        return Ok(());
    };
    let allowed = fs::canonicalize(allowed).map_err(|e| {
        AppError::usage(format!("--allowed-dir {allowed:?} is not accessible: {e}"))
    })?;
    for (name, path) in [
        ("--out", opts.out.as_ref()),
        ("--still-out", opts.still_out.as_ref()),
        ("--cache-dir", opts.cache_dir.as_ref()),
    ] {
        if let Some(path) = path {
            let resolved = canonicalize_lenient(path)?;
            if !resolved.starts_with(&allowed) {
                return Err(AppError::usage(format!(
                    "{name} {path:?} resolves outside --allowed-dir {allowed:?}"
                )));
            }
        }
    }
    Ok(())
}

fn is_temp_candidate(name: &str) -> bool {
    name.starts_with("roulette-")
        && (name.ends_with(".webp") || name.ends_with(".gif") || name.ends_with(".png"))
}

/// Delete our own default-temp output files older than `ttl` seconds.  Cache
/// paths and caller-provided out/still paths are never candidates.
pub fn cleanup_temp_files(ttl_secs: u64, protected: &[PathBuf]) {
    if ttl_secs == 0 {
        return;
    }
    let dir = std::env::temp_dir().join("roulette-gif");
    let Ok(entries) = fs::read_dir(&dir) else {
        return;
    };
    let now = SystemTime::now();
    let protected = protected
        .iter()
        .filter_map(|p| canonicalize_lenient(p).ok())
        .collect::<Vec<_>>();
    let registered = TEMP_PROTECTED
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .unwrap_or_default();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !is_temp_candidate(&name) {
            continue;
        }
        let path = entry.path();
        if protected.iter().any(|p| path == *p) {
            continue;
        }
        if let Ok(canon) = canonicalize_lenient(&path) {
            if protected.iter().any(|p| canon == *p) || registered.contains(&canon) {
                continue;
            }
            if let Ok(meta) = entry.metadata() {
                if let Ok(modified) = meta.modified() {
                    if now.duration_since(modified).unwrap_or_default().as_secs() >= ttl_secs {
                        let _ = fs::remove_file(&path);
                    }
                }
            }
        }
    }
}

pub fn remember_temp_path(path: &Path) {
    if let Ok(canon) = canonicalize_lenient(path) {
        if let Ok(mut g) = TEMP_PROTECTED.lock() {
            g.get_or_insert_with(HashSet::new).insert(canon);
        }
    }
}

fn ensure_parent(path: &Path) -> Result<(), AppError> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| {
                AppError::runtime(format!("cannot create directory {parent:?}: {e}"))
            })?;
        }
    }
    Ok(())
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), AppError> {
    ensure_parent(path)?;
    let tmp = path.with_extension(format!("tmp-{}", unique_suffix()));
    fs::write(&tmp, bytes).map_err(|e| AppError::runtime(format!("cannot write {tmp:?}: {e}")))?;
    match fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(_) if path.exists() => {
            let _ = fs::remove_file(path);
            fs::rename(&tmp, path).map_err(|e| {
                let _ = fs::remove_file(&tmp);
                AppError::runtime(format!("cannot replace {path:?}: {e}"))
            })
        }
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(AppError::runtime(format!("cannot rename to {path:?}: {e}")))
        }
    }
}

fn format_key(opts: &GenOptions) -> String {
    match opts.format {
        Format::Gif => "gif".to_string(),
        Format::Webp => match opts.webp_mode {
            Some(mode) => format!(
                "webp-{}-q{}",
                mode.name(),
                opts.quality.unwrap_or(match mode {
                    WebpMode::Lossless => 0,
                    WebpMode::Near => 70,
                    WebpMode::Lossy => 90,
                })
            ),
            None => "webp-auto".to_string(),
        },
    }
}

fn effective_fps(opts: &GenOptions) -> u32 {
    if opts.format == Format::Webp {
        25
    } else {
        opts.fps
    }
}

fn cache_dir_for(
    cache_dir: &Path,
    format_key: &str,
    layout: Layout,
    end_at: EndAt,
    fps: u32,
    spin_key: &str,
) -> PathBuf {
    cache_dir
        .join(CACHE_ART_VERSION)
        .join(format_key)
        .join(layout.name())
        .join(end_at.name())
        .join(format!("fps{fps}"))
        .join(spin_key)
}

fn cache_paths(
    cache_dir: &Path,
    format: Format,
    format_key: &str,
    layout: Layout,
    end_at: EndAt,
    fps: u32,
    spin_key: &str,
    pocket: Pocket,
    variant: u32,
) -> (PathBuf, PathBuf) {
    let dir = cache_dir_for(cache_dir, format_key, layout, end_at, fps, spin_key);
    let stem = format!("{}_v{}", pocket.label(), variant);
    (
        dir.join(format!("{stem}.{}", format.ext())),
        dir.join(format!("{stem}.meta.json")),
    )
}

fn try_cache(
    opts: &GenOptions,
    spin_key: &str,
    started: Instant,
) -> Result<Option<GenResponse>, AppError> {
    let Some(cache_dir) = &opts.cache_dir else {
        return Ok(None);
    };
    if opts.no_cache || opts.seed.is_some() || opts.trace.is_some() {
        return Ok(None);
    }
    let mut candidates: Vec<(u32, PathBuf, PathBuf)> = Vec::new();
    match opts.variant {
        Some(v) => {
            let (gif, meta) = cache_paths(
                cache_dir,
                opts.format,
                &format_key(opts),
                opts.layout,
                opts.end_at,
                effective_fps(opts),
                spin_key,
                opts.pocket,
                v,
            );
            if gif.is_file() {
                candidates.push((v, gif, meta));
            }
        }
        None => {
            for v in 0..MAX_CACHE_VARIANTS {
                let (gif, meta) = cache_paths(
                    cache_dir,
                    opts.format,
                    &format_key(opts),
                    opts.layout,
                    opts.end_at,
                    effective_fps(opts),
                    spin_key,
                    opts.pocket,
                    v,
                );
                if gif.is_file() {
                    candidates.push((v, gif, meta));
                }
            }
        }
    }
    if candidates.is_empty() {
        return Ok(None);
    }
    let mut rng = Rng::from_entropy();
    let start = if candidates.len() == 1 {
        0
    } else {
        rng.range_u32(0, candidates.len() as u32) as usize
    };
    for k in 0..candidates.len() {
        let (v, gif, meta_path) = &candidates[(start + k) % candidates.len()];
        let meta_raw = match fs::read(meta_path) {
            Ok(m) => m,
            Err(_) => continue,
        };
        let meta: CacheMeta = match serde_json::from_slice(&meta_raw) {
            Ok(m) => m,
            Err(_) => continue,
        };
        let size = match fs::metadata(&gif) {
            Ok(m) => m.len(),
            Err(_) => continue,
        };
        let final_path = if let Some(out) = &opts.out {
            let out = absolute(out.clone())?;
            ensure_parent(&out)?;
            if &out != gif {
                if out.exists() {
                    let _ = fs::remove_file(&out);
                }
                if fs::hard_link(gif, &out).is_err() {
                    fs::copy(gif, &out).map_err(|e| {
                        AppError::runtime(format!("cannot copy cached GIF to {out:?}: {e}"))
                    })?;
                }
            }
            out
        } else {
            gif.to_path_buf()
        };
        let still_path = if opts.no_still {
            None
        } else {
            let target = match &opts.still_out {
                Some(p) => absolute(p.clone())?,
                None => final_path.with_extension("png"),
            };
            let cached = gif.with_extension("png");
            if target != cached {
                ensure_parent(&target)?;
                if target.exists() {
                    let _ = fs::remove_file(&target);
                }
                let linked = fs::hard_link(&cached, &target).is_ok();
                if !linked && cached.is_file() {
                    fs::copy(&cached, &target).map_err(|e| {
                        AppError::runtime(format!("cannot copy cached still to {target:?}: {e}"))
                    })?;
                }
            }
            if target.is_file() {
                Some(target.to_string_lossy().into_owned())
            } else {
                None
            }
        };
        let gen_ms = (started.elapsed().as_micros() / 1000) as u64;
        if opts.verbose {
            eprintln!(
                "[roulette-gif] cache hit variant={} path={} meta={:?}",
                v,
                final_path.display(),
                meta_path
            );
        }
        return Ok(Some(GenResponse {
            ok: true,
            path: final_path.to_string_lossy().into_owned(),
            still_path,
            number: opts.pocket.json_number(),
            color: opts.pocket.color().name(),
            duration_ms: meta.duration_ms,
            settle_ms: meta.settle_ms,
            frames: meta.frames,
            width: meta.width,
            height: meta.height,
            size_bytes: size,
            gen_ms,
            cached: true,
            format: opts.format.name(),
            timings: None,
        }));
    }
    Ok(None)
}

fn store_cache(
    opts: &GenOptions,
    spin_key: &str,
    bytes: &[u8],
    still: Option<&[u8]>,
    resp: &GenResponse,
    variant: u32,
) -> Result<(), AppError> {
    let Some(cache_dir) = &opts.cache_dir else {
        return Ok(());
    };
    if opts.no_cache || opts.seed.is_some() || opts.trace.is_some() {
        return Ok(());
    }
    let (gif, meta_path) = cache_paths(
        cache_dir,
        opts.format,
        &format_key(opts),
        opts.layout,
        opts.end_at,
        effective_fps(opts),
        spin_key,
        opts.pocket,
        variant,
    );
    if !gif.is_file() {
        atomic_write(&gif, bytes)?;
    }
    if let Some(still) = still {
        let still_path = gif.with_extension("png");
        if !still_path.is_file() {
            atomic_write(&still_path, still)?;
        }
    }
    if !meta_path.is_file() {
        let meta = CacheMeta {
            frames: resp.frames,
            settle_ms: resp.settle_ms,
            duration_ms: resp.duration_ms,
            width: resp.width,
            height: resp.height,
        };
        let meta_bytes = serde_json::to_vec(&meta)
            .map_err(|e| AppError::runtime(format!("cannot encode cache metadata: {e}")))?;
        atomic_write(&meta_path, &meta_bytes)?;
    }
    Ok(())
}

struct EncodePhase {
    render_ms: f64,
    quantize_ms: f64,
    diff_ms: f64,
    lzw_ms: f64,
    container_ms: f64,
}

fn render_and_encode(
    opts: &GenOptions,
    plan: &SpinPlan,
    timeline: &Timeline,
    a: &crate::assets::Assets,
) -> Result<(Vec<u8>, EncodeStats, EncodePhase), AppError> {
    let geometry: &Geometry = &a.geo;
    let wheel_step_ms = if timeline.fps >= 50 {
        (timeline.frame_ms * 2) as f64
    } else {
        0.0
    };
    let timers = if opts.timings || opts.verbose {
        Some(std::sync::Arc::new(crate::render::RenderTimers::default()))
    } else {
        None
    };
    let mut renderer = Renderer::new(a, plan.clone())
        .with_frame_ms(timeline.frame_ms as f64)
        .with_wheel_step(wheel_step_ms);
    if let Some(t) = &timers {
        renderer = renderer.with_timers(std::sync::Arc::clone(t));
    }
    let render_start = Instant::now();
    let frames = renderer.render_all(&timeline.frame_times_ms);
    let render_wall_ms = render_start.elapsed().as_secs_f64() * 1000.0;
    let (wheel_ms, dynamic_ms) = timers
        .as_ref()
        .map(|t| {
            (
                t.wheel_ns.load(std::sync::atomic::Ordering::Relaxed) as f64 / 1_000_000.0,
                t.dynamic_ns.load(std::sync::atomic::Ordering::Relaxed) as f64 / 1_000_000.0,
            )
        })
        .unwrap_or((0.0, 0.0));
    let (gif, stats) = encode_gif(
        &frames,
        &timeline.delays_cs,
        geometry.width as u16,
        geometry.height as u16,
        a.palette,
        opts.loop_forever,
    )
    .map_err(AppError::runtime)?;
    if stats.duration_ms != timeline.duration_ms {
        return Err(AppError::runtime(format!(
            "internal timing mismatch: {} != {}",
            stats.duration_ms, timeline.duration_ms
        )));
    }
    let quantize_ms = if wheel_ms + dynamic_ms > 0.0 {
        render_wall_ms * wheel_ms / (wheel_ms + dynamic_ms)
    } else {
        0.0
    };
    let phase = EncodePhase {
        render_ms: (render_wall_ms - quantize_ms).max(0.0),
        quantize_ms,
        diff_ms: stats.diff_ns as f64 / 1_000_000.0,
        lzw_ms: stats.lzw_ns as f64 / 1_000_000.0,
        container_ms: stats.container_ns as f64 / 1_000_000.0,
    };
    Ok((gif, stats, phase))
}

fn webp_frame_times(plan: &SpinPlan, timeline: &Timeline) -> (Vec<u32>, u32) {
    let reveal_end = plan.reveal_start_ms() + 280.0 + timeline.frame_ms as f64 + 0.5;
    let mut times: Vec<u32> = timeline
        .frame_times_ms
        .iter()
        .copied()
        .filter(|&t| t as f64 <= reveal_end)
        .collect();
    if times.is_empty() {
        times.push(0);
    }
    (times, timeline.duration_ms)
}

#[cfg(feature = "webp")]
fn render_and_encode_webp(
    opts: &GenOptions,
    plan: &SpinPlan,
    timeline: &Timeline,
    a: &crate::assets::Assets,
) -> Result<(Vec<u8>, EncodeStats), AppError> {
    let (times, total_ms) = webp_frame_times(plan, timeline);
    let renderer = Renderer::new(a, plan.clone()).with_frame_ms(timeline.frame_ms as f64);
    let t_render = Instant::now();
    let frames: Vec<Vec<u8>> = times
        .par_iter()
        .map(|&t| renderer.render_rgba_at(t as f64))
        .collect();
    let render_ms = t_render.elapsed().as_millis();
    // Benchmarks: lossless and high-quality near-lossless exceed 4 MB on a
    // 400 px/25 fps spin, so the default is near-lossless with a quality
    // stepped down for longer animations.  Explicit modes honour the user's
    // choice and quality.
    let auto = opts.webp_mode.is_none();
    let (mode, default_q) = match opts.webp_mode {
        Some(m) => (
            m,
            match m {
                WebpMode::Lossless => 40,
                WebpMode::Near => 70,
                WebpMode::Lossy => 90,
            },
        ),
        None => {
            let q = if frames.len() <= 140 { 30 } else { 10 };
            (WebpMode::Near, q)
        }
    };
    let candidates = vec![mode];
    let mut last: Option<(Vec<u8>, WebpMode, u8)> = None;
    for mode in candidates {
        let q = opts.quality.unwrap_or(default_q);
        let t_enc = Instant::now();
        let bytes = encode_webp_segmented(
            &frames,
            a.geo.width,
            a.geo.height,
            &times,
            total_ms,
            opts.loop_forever,
            mode,
            q,
            8,
            opts.verbose,
        )
        .map_err(AppError::runtime)?;
        let size = bytes.len();
        if opts.verbose {
            eprintln!(
                "[roulette-gif] webp mode={} quality={} bytes={} frames={} render={}ms encode={}ms",
                mode.name(),
                q,
                size,
                frames.len(),
                render_ms,
                t_enc.elapsed().as_millis()
            );
        }
        if size <= TARGET_BYTES {
            last = Some((bytes, mode, q));
            break;
        }
        last = Some((bytes, mode, q));
        if !auto || opts.quality.is_some() {
            break;
        }
    }
    let (bytes, mode, q) = last.expect("at least one webp encode");
    if bytes.len() > HARD_FAIL_BYTES {
        return Err(AppError::runtime(format!(
            "WebP exceeds 6 MB hard limit ({} bytes, mode={}, quality={})",
            bytes.len(),
            mode.name(),
            q
        )));
    }
    let stats = EncodeStats {
        frames: frames.len(),
        duration_ms: total_ms,
        bytes: bytes.len(),
        raw_delta_bytes: 0,
        bbox_px: 0,
        lzw_bytes: 0,
        changed_px: 0,
        diff_ns: 0,
        lzw_ns: 0,
        container_ns: 0,
    };
    Ok((bytes, stats))
}

fn encode_still_png(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>, AppError> {
    let mut bytes = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut bytes, width, height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        let mut writer = enc
            .write_header()
            .map_err(|e| AppError::runtime(format!("cannot start PNG: {e}")))?;
        writer
            .write_image_data(rgba)
            .map_err(|e| AppError::runtime(format!("cannot encode PNG: {e}")))?;
    }
    Ok(bytes)
}

fn write_trace(
    opts: &GenOptions,
    plan: &SpinPlan,
    timeline: &Timeline,
    variant: u32,
    path: &Path,
) -> Result<(), AppError> {
    let a = assets().map_err(AppError::runtime)?;
    let mut frames = Vec::with_capacity(timeline.frame_times_ms.len());
    for (i, (&t, &delay)) in timeline
        .frame_times_ms
        .iter()
        .zip(timeline.delays_cs.iter())
        .enumerate()
    {
        let tm = t as f64;
        frames.push(TraceFrame {
            frame: i,
            t_ms: t,
            wheel_deg: plan.wheel_angle_at(tm).to_degrees().rem_euclid(360.0),
            ball_deg: plan.ball_abs_at(tm).to_degrees().rem_euclid(360.0),
            ball_wheel_deg: plan.ball_rel_at(tm).to_degrees().rem_euclid(360.0),
            radius: plan.ball_radius_at(tm, a.geo.track_r as f64, a.geo.rest_r as f64),
            scale: plan.ball_scale_at(tm),
            phase: plan.phase_at(tm).name(),
            delay_cs: delay,
        });
    }
    let hop_ms = plan.hop_total_ms();
    let hop_first_ms = plan.hop_first_ms();
    let metrics = serde_json::json!({
        "spin_ms": plan.settle_ms,
        "settle_ms": plan.settle_ms,
        "duration_ms": timeline.duration_ms,
        "tail_ms": plan.after_s * 1000.0,
        "tail_expected_ms": plan.tail_expected_ms,
        "track_ms": plan.track_s * 1000.0,
        "w0": plan.track_w0,
        "w_drop": plan.track_w_drop,
        "track_s": plan.track_s,
        "track_revs": plan.track_revs,
        "first_lap_ms": plan.first_lap_ms,
        "last_lap_ms": plan.last_lap_ms,
        "drop_ms": plan.drop_ms,
        "drop_rise": plan.drop_rise,
        "u0": plan.u0,
        "u0_ppf": plan.u0,
        "u1_ppf": plan.u1,
        "hops": plan.hop_count,
        "hop_ms": hop_ms,
        "hop_first_ms": hop_first_ms,
        "rolls": plan.roll_count,
        "roll_ms": plan.roll_s * 1000.0,
        "roll_v0_ppf": plan.roll_v0_ppf,
        "roll_decel": plan.roll_decel,
        "last800_ppf": plan.roll_last800_ppf,
        "last3_ms": plan.last3_ms,
        "teeter_ms": plan.teeter_ms,
        "teetered": plan.teetered,
        "fret_ticks": plan.fret_ticks.len(),
        "d_pockets": plan.d_pockets,
        "last600_pockets": plan.last600_pockets,
        "last_hop_pockets": plan.last_hop_pockets,
        "wheel_v0": plan.wheel_v0,
        "wheel_stop_ms": plan.wheel_stop_ms,
        "wheel_brake_start_ms": plan.wheel_brake_start_ms,
        "wheel_end_rev_s": plan.wheel_speed_rev_s(plan.hold_end_ms_public()),
        "rel_error_deg": plan.final_rel_error_deg(),
        "end_at_error_deg": plan.end_at_error_deg(),
    });
    let trace = TraceFile {
        ok: true,
        number: opts.pocket.json_number(),
        layout: opts.layout.name(),
        end_at: opts.end_at.name(),
        seed: plan.seed,
        variant,
        fps: timeline.fps,
        spin_spec: opts.spin.key(),
        settle_ms: timeline.settle_ms,
        duration_ms: timeline.duration_ms,
        hold_ms: timeline.hold_ms,
        wheel_dir: plan.wheel_dir,
        target_deg: plan.target_angle.to_degrees().rem_euclid(360.0),
        metrics,
        frames,
    };
    let bytes = serde_json::to_vec(&trace)
        .map_err(|e| AppError::runtime(format!("cannot encode trace: {e}")))?;
    atomic_write(path, &bytes)
}

pub fn generate(opts: &GenOptions, started: Instant) -> Result<GenResponse, AppError> {
    validate_allowed(opts)?;
    let mut protected = Vec::new();
    if let Some(p) = &opts.out {
        protected.push(absolute(p.clone())?);
        remember_temp_path(p);
    }
    if let Some(p) = &opts.still_out {
        protected.push(absolute(p.clone())?);
        remember_temp_path(p);
    }
    cleanup_temp_files(opts.tmp_ttl, &protected);
    let spin_key = opts.spin.key();
    let cache_active =
        opts.cache_dir.is_some() && !opts.no_cache && opts.seed.is_none() && opts.trace.is_none();
    if let Some(hit) = try_cache(opts, &spin_key, started)? {
        return Ok(hit);
    }

    let base_seed = match opts.seed {
        Some(s) => s,
        None => {
            let mut r = Rng::from_entropy();
            r.next_u64()
        }
    };
    let variant = opts.variant.unwrap_or_else(|| {
        if cache_active {
            let mut r = Rng::from_entropy();
            r.range_u32(0, MAX_CACHE_VARIANTS)
        } else {
            0
        }
    });
    let seed = if cache_active {
        mix_seed(base_seed, variant as u64)
    } else {
        base_seed
    };

    let mut spin_rng = Rng::new(mix_seed(seed, SPIN_LEN_SALT));
    let raw_spin_ms = opts.spin.choose(&mut spin_rng);
    // WebP uses a true 40 ms frame grid, so quantise the spin length to the
    // same grid and keep the 25 fps timeline unchanged.
    let spin_ms = if opts.format == Format::Webp {
        (((raw_spin_ms as f64) / 40.0).round() as u32 * 40).clamp(4000, 9480)
    } else {
        raw_spin_ms
    };
    let fps = effective_fps(opts);
    let mut timeline = Timeline::new(spin_ms, fps).map_err(AppError::usage)?;
    // GIF: long spins exceed the 4 MB target at 20 fps as well (5 cs is about
    // 4.6 MB), so jump straight to 6 cs.
    if opts.format == Format::Gif && spin_ms > 7000 && fps > 20 {
        timeline = Timeline::with_delay(spin_ms, 6).map_err(AppError::usage)?;
    }
    let sim_start = Instant::now();
    let pre_plan_ms = sim_start.saturating_duration_since(started).as_secs_f64() * 1000.0;
    let plan = SpinPlan::new(
        opts.layout,
        opts.pocket,
        timeline.settle_ms,
        seed,
        opts.end_at,
    );
    let sim_ms = sim_start.elapsed().as_secs_f64() * 1000.0;

    let asset_start = Instant::now();
    let a = assets().map_err(AppError::runtime)?;
    let asset_ms = asset_start.elapsed().as_secs_f64() * 1000.0;
    let geometry: &Geometry = &a.geo;

    let still_time = if opts.format == Format::Webp {
        webp_frame_times(&plan, &timeline)
            .0
            .last()
            .copied()
            .unwrap_or(timeline.settle_ms) as f64
    } else {
        timeline
            .frame_times_ms
            .last()
            .copied()
            .unwrap_or(timeline.settle_ms) as f64
    };
    let still_handle = if opts.no_still {
        None
    } else {
        let plan = plan.clone();
        let frame_ms = timeline.frame_ms as f64;
        let wheel_step_ms = if timeline.fps >= 50 {
            (timeline.frame_ms * 2) as f64
        } else {
            0.0
        };
        let width = geometry.width;
        let height = geometry.height;
        Some(std::thread::spawn(
            move || -> Result<(Vec<u8>, f64), AppError> {
                let t0 = Instant::now();
                let renderer = Renderer::new(a, plan)
                    .with_frame_ms(frame_ms)
                    .with_wheel_step(wheel_step_ms);
                let rgba = renderer.render_rgba_at(still_time);
                let png = encode_still_png(&rgba, width, height)?;
                Ok((png, t0.elapsed().as_secs_f64() * 1000.0))
            },
        ))
    };

    let mut render_ms = 0u128;
    let mut phase_render = 0.0f64;
    let mut phase_quantize = 0.0f64;
    let mut phase_diff = 0.0f64;
    let mut phase_lzw = 0.0f64;
    let mut phase_container = 0.0f64;
    let (encoded, stats) = if opts.format == Format::Webp {
        #[cfg(feature = "webp")]
        {
            let t_render = Instant::now();
            let out = render_and_encode_webp(opts, &plan, &timeline, a)?;
            render_ms += t_render.elapsed().as_millis();
            out
        }
        #[cfg(not(feature = "webp"))]
        {
            return Err(AppError::usage(
                "this build has no WebP support (enable the webp feature)",
            ));
        }
    } else {
        let base_delay = timeline.frame_delay_cs;
        let mut delays = vec![base_delay];
        for d in [4u32, 5, 6, 8] {
            if d > base_delay && !delays.contains(&d) {
                delays.push(d);
            }
        }
        let mut out = Vec::new();
        let mut stats = None;
        let mut attempt = 0usize;
        while attempt < delays.len() {
            let delay = delays[attempt];
            if delay != timeline.frame_delay_cs {
                timeline = Timeline::with_delay(spin_ms, delay).map_err(AppError::usage)?;
            }
            let t_render = Instant::now();
            let (g, st, ph) = render_and_encode(opts, &plan, &timeline, a)?;
            render_ms += t_render.elapsed().as_millis();
            phase_render += ph.render_ms;
            phase_quantize += ph.quantize_ms;
            phase_diff += ph.diff_ms;
            phase_lzw += ph.lzw_ms;
            phase_container += ph.container_ms;
            if opts.verbose && attempt > 0 {
                eprintln!(
                    "[roulette-gif] retry delay={}cs bytes={} frames={}",
                    delay, st.bytes, st.frames
                );
            }
            let fits = st.bytes <= TARGET_BYTES;
            out = g;
            stats = Some(st);
            if fits {
                break;
            }
            attempt += 1;
        }
        let stats = stats.expect("at least one render");
        if stats.bytes > HARD_FAIL_BYTES {
            return Err(AppError::runtime(format!(
                "GIF exceeds 6 MB hard limit ({} bytes)",
                stats.bytes
            )));
        }
        (out, stats)
    };
    #[cfg(feature = "webp")]
    if opts.format == Format::Webp {
        phase_render = render_ms as f64;
    }
    if stats.bytes > TARGET_BYTES && opts.verbose {
        eprintln!(
            "[roulette-gif] warning: {} bytes exceeds the 4 MB target",
            stats.bytes
        );
    }

    let cache_gif = if cache_active {
        Some(
            cache_paths(
                opts.cache_dir.as_ref().unwrap(),
                opts.format,
                &format_key(opts),
                opts.layout,
                opts.end_at,
                effective_fps(opts),
                &spin_key,
                opts.pocket,
                variant,
            )
            .0,
        )
    } else {
        None
    };
    let out_path = if let Some(out) = &opts.out {
        absolute(out.clone())?
    } else if let Some(cg) = &cache_gif {
        cg.clone()
    } else {
        let dir = std::env::temp_dir().join("roulette-gif");
        fs::create_dir_all(&dir)
            .map_err(|e| AppError::runtime(format!("cannot create temp directory {dir:?}: {e}")))?;
        dir.join(format!(
            "roulette-{}-{}.{}",
            opts.pocket.label().replace("00", "dz"),
            unique_suffix(),
            opts.format.ext()
        ))
    };

    let t_write = Instant::now();
    ensure_parent(&out_path)?;
    atomic_write(&out_path, &encoded)?;
    if let Some(cg) = &cache_gif {
        if *cg != out_path {
            atomic_write(cg, &encoded)?;
        }
    }
    let write_ms = t_write.elapsed().as_millis();
    let (still, still_work_ms) = match still_handle {
        Some(handle) => {
            let (png, work_ms) = handle
                .join()
                .map_err(|_| AppError::runtime("still render thread panicked"))??;
            (Some(png), work_ms)
        }
        None => (None, 0.0),
    };
    let t_still_write = Instant::now();
    let still_path = if let Some(still_bytes) = &still {
        let target = match &opts.still_out {
            Some(p) => absolute(p.clone())?,
            None => out_path.with_extension("png"),
        };
        if target == out_path {
            return Err(AppError::usage(
                "--still-out must not be the same path as the animated output",
            ));
        }
        ensure_parent(&target)?;
        atomic_write(&target, still_bytes)?;
        Some(target.to_string_lossy().into_owned())
    } else {
        None
    };
    let still_write_ms = t_still_write.elapsed().as_secs_f64() * 1000.0;
    let still_ms = still_work_ms + still_write_ms;

    let phase_timings = if opts.timings || opts.verbose {
        Some(PhaseTimings {
            startup_ms: pre_plan_ms + asset_ms,
            sim_ms,
            render_ms: phase_render,
            quantize_ms: phase_quantize,
            diff_ms: phase_diff,
            lzw_ms: phase_lzw,
            container_ms: phase_container,
            write_ms: write_ms as f64,
            still_ms,
            total_ms: started.elapsed().as_secs_f64() * 1000.0,
        })
    } else {
        None
    };
    if opts.verbose {
        if let Some(t) = &phase_timings {
            eprintln!(
                "[roulette-gif] phases startup={:.2} sim={:.2} render={:.2} quantize={:.2} diff={:.2} lzw={:.2} container={:.2} write={:.2} still={:.2} total={:.2} ms",
                t.startup_ms,
                t.sim_ms,
                t.render_ms,
                t.quantize_ms,
                t.diff_ms,
                t.lzw_ms,
                t.container_ms,
                t.write_ms,
                t.still_ms,
                t.total_ms
            );
        }
    }
    let timings = if opts.timings { phase_timings } else { None };

    let resp = GenResponse {
        ok: true,
        path: out_path.to_string_lossy().into_owned(),
        still_path,
        number: opts.pocket.json_number(),
        color: opts.pocket.color().name(),
        duration_ms: stats.duration_ms,
        settle_ms: timeline.settle_ms,
        frames: stats.frames,
        width: geometry.width,
        height: geometry.height,
        size_bytes: stats.bytes as u64,
        gen_ms: (started.elapsed().as_micros() / 1000) as u64,
        cached: false,
        format: opts.format.name(),
        timings,
    };

    store_cache(opts, &spin_key, &encoded, still.as_deref(), &resp, variant)?;

    if let Some(trace_path) = &opts.trace {
        let trace_path = absolute(trace_path.clone())?;
        write_trace(opts, &plan, &timeline, variant, &trace_path)?;
    }

    if opts.verbose {
        let final_w = plan
            .wheel_angle_at(timeline.settle_ms as f64)
            .rem_euclid(crate::wheel::TAU);
        let final_b = plan
            .ball_abs_at(timeline.settle_ms as f64)
            .rem_euclid(crate::wheel::TAU);
        let final_hold = plan
            .wheel_angle_at(plan.hold_end_ms_public())
            .rem_euclid(crate::wheel::TAU);
        let final_hold_ball = plan
            .ball_abs_at(plan.hold_end_ms_public())
            .rem_euclid(crate::wheel::TAU);
        let target = plan.target_angle.rem_euclid(crate::wheel::TAU);
        eprintln!(
            "[roulette-gif] seed={} variant={} layout={} number={} color={} end_at={} spin={} fps={} delay={}cs frame_ms={} hold_ms={} duration={} settle={} render_frames={} emitted={} trace={:?}",
            plan.seed, variant, opts.layout.name(), opts.pocket, opts.pocket.color().name(),
            opts.end_at.name(), opts.spin.label(), timeline.fps, timeline.frame_delay_cs,
            timeline.frame_ms, timeline.hold_ms, stats.duration_ms,
            timeline.settle_ms, timeline.frame_times_ms.len(), stats.frames, opts.trace
        );
        eprintln!(
            "META final_wheel_deg={:.6} final_ball_deg={:.6} final_hold_wheel_deg={:.6} final_hold_ball_deg={:.6} target_deg={:.6} rel_error_deg={:.6} settle_ms={} spin_ms={}",
            final_w.to_degrees(), final_b.to_degrees(), final_hold.to_degrees(),
            final_hold_ball.to_degrees(),
            target.to_degrees(), plan.final_rel_error_deg(), timeline.settle_ms, timeline.settle_ms
        );
        eprintln!(
            "[roulette-gif] hold wheel delta deg={:.4} stop_speed={:.4}",
            (plan.wheel_angle_at(plan.hold_end_ms_public())
                - plan.wheel_angle_at(plan.wheel_stop_ms))
            .to_degrees(),
            plan.wheel_speed_rev_s(plan.hold_end_ms_public())
        );
        eprintln!("{}", plan.metrics_line());
        eprintln!(
            "[roulette-gif] timings render={}ms still={}ms write={}ms size={} still_bytes={:?} frames={} delay={}cs raw_delta={} bbox_px={} lzw={}",
            render_ms, still_ms, write_ms, stats.bytes, still.as_ref().map(|s| s.len()), stats.frames,
            timeline.frame_delay_cs, stats.raw_delta_bytes, stats.bbox_px, stats.lzw_bytes
        );
        eprintln!(
            "[roulette-gif] changed_px={} avg_changed={:.0}",
            stats.changed_px,
            stats.changed_px as f64 / stats.frames as f64
        );
        let _ = HOLD_MS;
    }

    Ok(resp)
}

pub fn print_json<T: Serialize>(value: &T) -> Result<(), AppError> {
    let stdout = std::io::stdout();
    let mut lock = stdout.lock();
    serde_json::to_writer(&mut lock, value)
        .map_err(|e| AppError::runtime(format!("cannot write JSON: {e}")))?;
    lock.write_all(b"\n")
        .map_err(|e| AppError::runtime(format!("cannot write stdout: {e}")))?;
    lock.flush().ok();
    Ok(())
}

pub fn write_error_json(err: &AppError) -> i32 {
    let v = ErrorResponse {
        ok: false,
        error: err.msg.clone(),
    };
    if let Err(e) = print_json(&v) {
        eprintln!("[roulette-gif] {e:?}");
    }
    err.code
}
