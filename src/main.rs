mod anim;
mod assets;
mod generate;
mod gifenc;
mod lzw;
mod render;
mod rng;
mod serve;
#[cfg(feature = "webp")]
mod webpenc;
mod wheel;

#[cfg(feature = "bake")]
mod bake;

use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Instant;

use anim::{EndAt, SpinSpec};
use generate::{generate, print_json, AppError, Format, GenOptions, WebpMode};
use wheel::{parse_pocket, Layout, Pocket};

fn parse_u32(s: &str, name: &str) -> Result<u32, AppError> {
    s.parse::<u32>()
        .map_err(|_| AppError::usage(format!("invalid {name}: {s:?}")))
}

fn parse_u64(s: &str, name: &str) -> Result<u64, AppError> {
    s.parse::<u64>()
        .map_err(|_| AppError::usage(format!("invalid {name}: {s:?}")))
}

fn parse_layout(s: &str) -> Result<Layout, AppError> {
    match s {
        "european" => Ok(Layout::European),
        "american" => Ok(Layout::American),
        _ => Err(AppError::usage(format!(
            "invalid --layout {s:?} (expected european or american)"
        ))),
    }
}

fn parse_format(s: &str) -> Result<Format, AppError> {
    match s {
        "webp" => Ok(Format::Webp),
        "gif" => Ok(Format::Gif),
        _ => Err(AppError::usage(format!(
            "invalid --format {s:?} (expected gif or webp)"
        ))),
    }
}

fn parse_webp_mode(s: &str) -> Result<WebpMode, AppError> {
    match s {
        "lossless" => Ok(WebpMode::Lossless),
        "near" => Ok(WebpMode::Near),
        "lossy" => Ok(WebpMode::Lossy),
        _ => Err(AppError::usage(format!(
            "invalid --webp-mode {s:?} (expected lossless, near or lossy)"
        ))),
    }
}

fn format_from_path(p: &std::path::Path) -> Option<Format> {
    match p.extension().and_then(|x| x.to_str()) {
        Some("webp") | Some("WEBP") => Some(Format::Webp),
        Some("gif") | Some("GIF") => Some(Format::Gif),
        _ => None,
    }
}

fn parse_gen(args: Vec<OsString>) -> Result<GenOptions, AppError> {
    use lexopt::prelude::*;
    let mut parser = lexopt::Parser::from_args(args);
    let mut number: Option<String> = None;
    let mut out = None;
    let mut fps = 25u32;
    let mut spin = SpinSpec::Random;
    let mut seed = None;
    let mut layout = Layout::European;
    let mut loop_forever = false;
    let mut end_at = EndAt::Random;
    let mut trace = None;
    let mut still_out = None;
    let mut no_still = false;
    let mut cache_dir = None;
    let mut tmp_ttl = 600u64;
    let mut allowed_dir = None;
    let mut no_cache = false;
    let mut verbose = false;
    let mut variant = None;
    let mut format = None;
    let mut webp_mode = None;
    let mut quality = None;
    let mut timings = false;
    while let Some(arg) = parser.next().map_err(|e| AppError::usage(e.to_string()))? {
        match arg {
            Long("out") | Short('o') => {
                out = Some(PathBuf::from(parser.value().map_err(|e| {
                    AppError::usage(format!("--out needs a path: {e}"))
                })?))
            }
            Long("fps") => {
                fps = parse_u32(
                    &parser
                        .value()
                        .map_err(|e| AppError::usage(e.to_string()))?
                        .to_string_lossy(),
                    "--fps",
                )?
            }
            Long("spin-ms") | Long("spin_ms") => {
                let v = parser
                    .value()
                    .map_err(|e| AppError::usage(e.to_string()))?
                    .to_string_lossy()
                    .to_string();
                spin = SpinSpec::parse(&v).map_err(AppError::usage)?;
            }
            Long("trace") => {
                trace = Some(PathBuf::from(parser.value().map_err(|e| {
                    AppError::usage(format!("--trace needs a path: {e}"))
                })?))
            }
            Long("still-out") | Long("still_out") => {
                still_out = Some(PathBuf::from(parser.value().map_err(|e| {
                    AppError::usage(format!("--still-out needs a path: {e}"))
                })?))
            }
            Long("no-still") | Long("no_still") => no_still = true,
            Long("seed") => {
                seed = Some(parse_u64(
                    &parser
                        .value()
                        .map_err(|e| AppError::usage(e.to_string()))?
                        .to_string_lossy(),
                    "--seed",
                )?)
            }
            Long("variant") => {
                variant = Some(parse_u32(
                    &parser
                        .value()
                        .map_err(|e| AppError::usage(e.to_string()))?
                        .to_string_lossy(),
                    "--variant",
                )?)
            }
            Long("layout") => {
                layout = parse_layout(
                    &parser
                        .value()
                        .map_err(|e| AppError::usage(e.to_string()))?
                        .to_string_lossy(),
                )?
            }
            Long("loop") => {
                let v = parser
                    .value()
                    .map_err(|e| AppError::usage(e.to_string()))?
                    .to_string_lossy()
                    .to_string();
                loop_forever = match v.as_str() {
                    "once" => false,
                    "forever" => true,
                    _ => {
                        return Err(AppError::usage(format!(
                            "invalid --loop {v:?} (expected once or forever)"
                        )))
                    }
                };
            }
            Long("end-at") => {
                let v = parser
                    .value()
                    .map_err(|e| AppError::usage(e.to_string()))?
                    .to_string_lossy()
                    .to_string();
                end_at = match v.as_str() {
                    "top" => EndAt::Top,
                    "random" => EndAt::Random,
                    _ => {
                        return Err(AppError::usage(format!(
                            "invalid --end-at {v:?} (expected top or random)"
                        )))
                    }
                };
            }
            Long("cache-dir") => {
                cache_dir = Some(PathBuf::from(parser.value().map_err(|e| {
                    AppError::usage(format!("--cache-dir needs a path: {e}"))
                })?))
            }
            Long("tmp-ttl") => {
                tmp_ttl = parse_u64(
                    &parser
                        .value()
                        .map_err(|e| AppError::usage(e.to_string()))?
                        .to_string_lossy(),
                    "--tmp-ttl",
                )?;
            }
            Long("allowed-dir") => {
                allowed_dir = Some(PathBuf::from(parser.value().map_err(|e| {
                    AppError::usage(format!("--allowed-dir needs a path: {e}"))
                })?))
            }
            Long("format") => {
                format = Some(parse_format(
                    &parser
                        .value()
                        .map_err(|e| AppError::usage(e.to_string()))?
                        .to_string_lossy(),
                )?)
            }
            Long("webp-mode") => {
                webp_mode = Some(parse_webp_mode(
                    &parser
                        .value()
                        .map_err(|e| AppError::usage(e.to_string()))?
                        .to_string_lossy(),
                )?)
            }
            Long("quality") => {
                let q = parse_u32(
                    &parser
                        .value()
                        .map_err(|e| AppError::usage(e.to_string()))?
                        .to_string_lossy(),
                    "--quality",
                )?;
                if q > 100 {
                    return Err(AppError::usage("--quality must be 0..100"));
                }
                quality = Some(q as u8);
            }
            Long("timings") => timings = true,
            Long("no-cache") => no_cache = true,
            Long("verbose") | Short('v') => verbose = true,
            Long("help") | Short('h') => {
                print_help();
                std::process::exit(0);
            }
            Long("version") => {
                println!("roulette-gif {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            Value(v) => {
                if number.is_some() {
                    return Err(AppError::usage(format!(
                        "unexpected extra argument {:?}",
                        v.to_string_lossy()
                    )));
                }
                number = Some(v.to_string_lossy().into_owned());
            }
            other => {
                return Err(AppError::usage(format!(
                    "unexpected argument {other:?} (try --help)"
                )))
            }
        }
    }
    let number = number
        .ok_or_else(|| AppError::usage("missing <number> (0-36, or 00 with --layout american)"))?;
    let pocket = parse_pocket(&number, layout).map_err(AppError::usage)?;
    let cache_dir = match cache_dir {
        Some(p) => Some(std::path::absolute(&p).unwrap_or(p)),
        None => None,
    };
    let ext_format = out.as_ref().and_then(|p| format_from_path(p));
    if let (Some(explicit), Some(inferred)) = (format, ext_format) {
        if explicit != inferred {
            return Err(AppError::usage(format!(
                "--format {} disagrees with --out extension .{}",
                explicit.name(),
                inferred.ext()
            )));
        }
    }
    let format = format.or(ext_format).unwrap_or(Format::Gif);
    Ok(GenOptions {
        pocket,
        tmp_ttl,
        allowed_dir,
        layout,
        fps,
        spin,
        end_at,
        trace,
        still_out,
        no_still,
        out,
        seed,
        loop_forever,
        cache_dir,
        no_cache,
        verbose,
        variant,
        format,
        webp_mode,
        quality,
        timings,
    })
}

fn print_help() {
    println!(
        "roulette-gif {}
         
         Usage:
           roulette-gif <number> [--out PATH] [--format gif|webp] [--fps 25]
                        [--webp-mode lossless|near|lossy] [--quality N]
                        [--spin-ms 4000:9500] [--seed N] [--layout european|american]
                        [--loop once|forever] [--end-at top|random] [--trace PATH]
                        [--still-out PATH] [--no-still] [--cache-dir DIR] [--no-cache]
                        [--tmp-ttl SECS] [--allowed-dir DIR] [--variant N] [--timings] [--verbose]
           roulette-gif serve [--cache-dir DIR] [--tmp-ttl SECS] [--allowed-dir DIR]
           roulette-gif warm --cache-dir DIR [--format gif|webp] [--variants 4]
                             [--webp-mode lossless|near|lossy] [--quality N]
                             [--layout L] [--end-at top|random] [--spin-ms 4000:9500]
           roulette-gif bench [--format gif|webp] [--fps 25]
                            [--webp-mode lossless|near|lossy] [--quality N]
                            [--spin-ms 4000|4000:9500] [--layout L] [--reps N]
           roulette-gif sheet [<number>] [--out debug/contact-sheet.png] [--seed N] [--spin-ms N]
           roulette-gif bake
           roulette-gif quality <number> [--layout L] [--seed N] [--spin-ms N]
         
         Generation prints exactly one JSON line on stdout; diagnostics go to stderr.
         Default format is gif; --format webp is the true-colour opt-in.",
        env!("CARGO_PKG_VERSION")
    );
}

fn run_warm(args: Vec<OsString>) -> Result<(), AppError> {
    use lexopt::prelude::*;
    let mut parser = lexopt::Parser::from_args(args);
    let mut cache_dir: Option<PathBuf> = None;
    let mut variants = 4u32;
    let mut layout = Layout::European;
    let mut fps = 25u32;
    let mut spin = SpinSpec::Random;
    let mut end_at = EndAt::Random;
    let mut verbose = true;
    let mut format = Format::Gif;
    let mut webp_mode = None;
    let mut quality = None;
    while let Some(arg) = parser.next().map_err(|e| AppError::usage(e.to_string()))? {
        match arg {
            Long("cache-dir") => {
                cache_dir = Some(PathBuf::from(parser.value().map_err(|e| {
                    AppError::usage(format!("--cache-dir needs a path: {e}"))
                })?))
            }
            Long("variants") => {
                variants = parse_u32(
                    &parser
                        .value()
                        .map_err(|e| AppError::usage(e.to_string()))?
                        .to_string_lossy(),
                    "--variants",
                )?;
                if variants == 0 || variants > 32 {
                    return Err(AppError::usage("--variants must be 1..32"));
                }
            }
            Long("layout") => {
                layout = parse_layout(
                    &parser
                        .value()
                        .map_err(|e| AppError::usage(e.to_string()))?
                        .to_string_lossy(),
                )?
            }
            Long("fps") => {
                fps = parse_u32(
                    &parser
                        .value()
                        .map_err(|e| AppError::usage(e.to_string()))?
                        .to_string_lossy(),
                    "--fps",
                )?
            }
            Long("spin-ms") | Long("spin_ms") => {
                let v = parser
                    .value()
                    .map_err(|e| AppError::usage(e.to_string()))?
                    .to_string_lossy()
                    .to_string();
                spin = SpinSpec::parse(&v).map_err(AppError::usage)?;
            }
            Long("end-at") => {
                let v = parser
                    .value()
                    .map_err(|e| AppError::usage(e.to_string()))?
                    .to_string_lossy()
                    .to_string();
                end_at = match v.as_str() {
                    "top" => EndAt::Top,
                    "random" => EndAt::Random,
                    _ => {
                        return Err(AppError::usage(format!(
                            "invalid --end-at {v:?} (expected top or random)"
                        )))
                    }
                };
            }
            Long("format") => {
                format = parse_format(
                    &parser
                        .value()
                        .map_err(|e| AppError::usage(e.to_string()))?
                        .to_string_lossy(),
                )?
            }
            Long("webp-mode") => {
                webp_mode = Some(parse_webp_mode(
                    &parser
                        .value()
                        .map_err(|e| AppError::usage(e.to_string()))?
                        .to_string_lossy(),
                )?)
            }
            Long("quality") => {
                let q = parse_u32(
                    &parser
                        .value()
                        .map_err(|e| AppError::usage(e.to_string()))?
                        .to_string_lossy(),
                    "--quality",
                )?;
                if q > 100 {
                    return Err(AppError::usage("--quality must be 0..100"));
                }
                quality = Some(q as u8);
            }
            Long("quiet") => verbose = false,
            Long("help") | Short('h') => {
                print_help();
                std::process::exit(0);
            }
            other => {
                return Err(AppError::usage(format!(
                    "unexpected warm argument {other:?}"
                )))
            }
        }
    }
    let cache_dir = cache_dir.ok_or_else(|| AppError::usage("warm requires --cache-dir DIR"))?;
    let cache_dir = std::path::absolute(&cache_dir).unwrap_or(cache_dir);
    std::fs::create_dir_all(&cache_dir)
        .map_err(|e| AppError::runtime(format!("cannot create cache dir: {e}")))?;
    let pockets: Vec<Pocket> = layout.pockets().to_vec();
    let mut done = 0usize;
    let start_all = Instant::now();
    for &pocket in &pockets {
        for v in 0..variants {
            let started = Instant::now();
            let opts = GenOptions {
                pocket,
                tmp_ttl: 600,
                allowed_dir: None,
                layout,
                fps,
                spin,
                end_at,
                trace: None,
                still_out: None,
                no_still: false,
                out: None,
                seed: None,
                loop_forever: false,
                cache_dir: Some(cache_dir.clone()),
                no_cache: false,
                verbose: false,
                variant: Some(v),
                format,
                webp_mode,
                quality,
                timings: false,
            };
            let resp = generate(&opts, started)?;
            done += 1;
            if verbose {
                eprintln!(
                    "[warm] {:>2}/{} {} v{:<2} {} {}ms {}",
                    done,
                    pockets.len() as u32 * variants,
                    pocket,
                    v,
                    if resp.cached { "hit " } else { "gen " },
                    resp.gen_ms,
                    human_bytes(resp.size_bytes)
                );
            }
        }
    }
    let summary = serde_json::json!({
        "ok": true,
        "layout": layout.name(),
        "end_at": end_at.name(),
        "spin": spin.label(),
        "numbers": pockets.len(),
        "variants": variants,
        "files": done,
        "gen_ms": start_all.elapsed().as_millis() as u64,
        "cache_dir": cache_dir.to_string_lossy(),
    });
    print_json(&summary)?;
    Ok(())
}

fn human_bytes(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.2}MB", n as f64 / 1_000_000.0)
    } else if n >= 1000 {
        format!("{:.0}KB", n as f64 / 1000.0)
    } else {
        format!("{n}B")
    }
}

fn percentile(sorted: &[u64], p: f64) -> u64 {
    if sorted.is_empty() {
        return 0;
    }
    let idx = ((sorted.len() - 1) as f64 * p).round() as usize;
    sorted[idx]
}

fn run_bench(args: Vec<OsString>) -> Result<(), AppError> {
    use lexopt::prelude::*;
    let mut parser = lexopt::Parser::from_args(args);
    let mut layout = Layout::European;
    let mut fps = 25u32;
    let mut spin = SpinSpec::Random;
    let mut reps = 1u32;
    let mut format = Format::Gif;
    let mut webp_mode = None;
    let mut quality = None;
    while let Some(arg) = parser.next().map_err(|e| AppError::usage(e.to_string()))? {
        match arg {
            Long("layout") => {
                layout = parse_layout(
                    &parser
                        .value()
                        .map_err(|e| AppError::usage(e.to_string()))?
                        .to_string_lossy(),
                )?
            }
            Long("fps") => {
                fps = parse_u32(
                    &parser
                        .value()
                        .map_err(|e| AppError::usage(e.to_string()))?
                        .to_string_lossy(),
                    "--fps",
                )?
            }
            Long("spin-ms") | Long("spin_ms") => {
                let v = parser
                    .value()
                    .map_err(|e| AppError::usage(e.to_string()))?
                    .to_string_lossy()
                    .to_string();
                spin = SpinSpec::parse(&v).map_err(AppError::usage)?;
            }
            Long("format") => {
                format = parse_format(
                    &parser
                        .value()
                        .map_err(|e| AppError::usage(e.to_string()))?
                        .to_string_lossy(),
                )?
            }
            Long("webp-mode") => {
                webp_mode = Some(parse_webp_mode(
                    &parser
                        .value()
                        .map_err(|e| AppError::usage(e.to_string()))?
                        .to_string_lossy(),
                )?)
            }
            Long("quality") => {
                let q = parse_u32(
                    &parser
                        .value()
                        .map_err(|e| AppError::usage(e.to_string()))?
                        .to_string_lossy(),
                    "--quality",
                )?;
                if q > 100 {
                    return Err(AppError::usage("--quality must be 0..100"));
                }
                quality = Some(q as u8);
            }
            Long("reps") => {
                reps = parse_u32(
                    &parser
                        .value()
                        .map_err(|e| AppError::usage(e.to_string()))?
                        .to_string_lossy(),
                    "--reps",
                )?
                .max(1)
            }
            Long("help") | Short('h') => {
                print_help();
                std::process::exit(0);
            }
            other => {
                return Err(AppError::usage(format!(
                    "unexpected bench argument {other:?}"
                )))
            }
        }
    }
    println!(
        "roulette-gif bench  layout={} fps={} spin={} reps={} canvas=400x400 format={}",
        layout.name(),
        fps,
        spin.label(),
        reps,
        format.name()
    );
    println!(
        "{:<7} {:>8} {:>10} {:>7} {:>9}",
        "number", "gen_ms", "size_bytes", "frames", "duration"
    );
    let temp = std::env::temp_dir().join("roulette-gif-bench");
    std::fs::create_dir_all(&temp).map_err(|e| AppError::runtime(format!("temp: {e}")))?;
    let _ = crate::assets::assets();
    let start_all = Instant::now();
    let pockets = layout.pockets();
    let mut best: Vec<u64> = vec![u64::MAX; pockets.len()];
    let mut sizes_bytes = Vec::new();
    for (pocket_idx, &pocket) in pockets.iter().enumerate() {
        for rep in 0..reps {
            let started = Instant::now();
            let out = temp.join(format!("400-{}-{}.gif", pocket.label(), rep));
            let opts = GenOptions {
                pocket,
                tmp_ttl: 0,
                allowed_dir: None,
                layout,
                fps,
                spin,
                end_at: EndAt::Random,
                trace: None,
                still_out: None,
                no_still: false,
                out: Some(out.clone()),
                seed: Some(0x5eed_0000 + rep as u64 * 7919 + pocket_index(layout, pocket) as u64),
                loop_forever: false,
                cache_dir: None,
                no_cache: true,
                verbose: false,
                variant: None,
                format,
                webp_mode,
                quality,
                timings: false,
            };
            let resp = generate(&opts, started)?;
            let _ = std::fs::remove_file(&out);
            let _ = std::fs::remove_file(out.with_extension("png"));
            best[pocket_idx] = best[pocket_idx].min(resp.gen_ms);
            sizes_bytes.push(resp.size_bytes);
            if rep == reps - 1 {
                println!(
                    "{:<7} {:>8} {:>10} {:>7} {:>8}ms",
                    pocket.label(),
                    best[pocket_idx],
                    resp.size_bytes,
                    resp.frames,
                    resp.duration_ms
                );
            }
        }
    }
    // Environmental I/O stalls show up as isolated 5-10x samples.  With
    // --reps > 1 each pocket reports its fastest run, so p95 reflects the
    // generator rather than the antivirus/disk hiccup that hit one sample.
    let times = best;
    let mut sorted = times.clone();
    sorted.sort_unstable();
    let sum: u64 = times.iter().sum();
    let mean = sum as f64 / times.len() as f64;
    let mean_size = sizes_bytes.iter().sum::<u64>() as f64 / sizes_bytes.len() as f64;
    println!(
        "format={} canvas=400 gen_min={}ms gen_mean={:.1}ms gen_p95={}ms gen_max={}ms mean_size={} total={}ms",
        format.name(),
        sorted[0],
        mean,
        percentile(&sorted, 0.95),
        sorted[sorted.len() - 1],
        human_bytes(mean_size as u64),
        start_all.elapsed().as_millis()
    );
    Ok(())
}

fn pocket_index(layout: Layout, pocket: Pocket) -> usize {
    layout.index_of(pocket).unwrap_or(0)
}

#[cfg(feature = "bake")]
fn run_quality(args: Vec<OsString>) -> Result<(), AppError> {
    let opts = parse_gen(args)?;
    let seed = opts.seed.unwrap_or(12345);
    let mut rng = crate::rng::Rng::new(seed);
    let spin = opts.spin.choose(&mut rng);
    let timeline = crate::anim::Timeline::new(spin, 25).map_err(AppError::usage)?;
    let plan = crate::anim::SpinPlan::new(
        opts.layout,
        opts.pocket,
        timeline.settle_ms,
        seed,
        crate::anim::EndAt::Random,
    );
    let a = crate::assets::assets().map_err(AppError::runtime)?;
    let art = crate::bake::build_ref_art(opts.layout, a.geo.width)?;
    let renderer =
        crate::render::Renderer::new(a, plan.clone()).with_frame_ms(timeline.frame_ms as f64);
    let settle = plan.settle_ms as f64;
    let track = plan.track_leave_ms as f64;
    let land = plan.touchdown_ms() + plan.hop_total_ms();
    let mut times = vec![
        track * 0.15,
        track * 0.45,
        track * 0.8,
        track + plan.drop_ms * 0.25,
        track + plan.drop_ms * 0.65,
        land + 100.0,
        land + plan.roll_s * 500.0,
        settle - 200.0,
        settle,
        settle + 300.0,
    ];
    times.sort_by(|a, b| a.partial_cmp(b).unwrap());
    times.dedup_by(|a, b| (*a - *b).abs() < 0.5);
    let mut frames = Vec::new();
    let mut min_psnr = f64::INFINITY;
    let mut max_mae = 0.0f64;
    let mut max_edge_mean = 0.0f64;
    let mut max_edge_p95 = 0.0f64;
    let mut total_specks = 0usize;
    for t in times {
        let actual = renderer.render_frame(t);
        let reference = crate::bake::render_ref_frame(&art, &plan, t);
        let (actual, reference, out_w, out_h) = (
            actual,
            reference,
            a.geo.width as usize,
            a.geo.height as usize,
        );
        let mut sq = 0.0f64;
        let mut abs = 0.0f64;
        let mut n = 0usize;
        for y in 0..out_h {
            for x in 0..out_w {
                let dx = x as f64 + 0.5 - a.geo.cx as f64;
                let dy = y as f64 + 0.5 - a.geo.cy as f64;
                if dx * dx + dy * dy > (a.geo.outer_r as f64) * (a.geo.outer_r as f64) {
                    continue;
                }
                let i = y * out_w + x;
                let ai = actual[i] as usize;
                let pal = ai * 3;
                let ar = a.palette[pal] as f64;
                let ag = a.palette[pal + 1] as f64;
                let ab = a.palette[pal + 2] as f64;
                let rr = reference[i * 4] as f64;
                let rg = reference[i * 4 + 1] as f64;
                let rb = reference[i * 4 + 2] as f64;
                for (x0, y0) in [(ar, rr), (ag, rg), (ab, rb)] {
                    let d = x0 - y0;
                    sq += d * d;
                    abs += d.abs();
                    n += 1;
                }
            }
        }
        // Edge-band and speck gates against the 4x supersampled reference.
        let w = out_w;
        let h = out_h;
        let ref_rgb = |i: usize| [reference[i * 4], reference[i * 4 + 1], reference[i * 4 + 2]];
        let mut edge_map = vec![false; w * h];
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                if reference[i * 4 + 3] < 128 {
                    continue;
                }
                let c = ref_rgb(i);
                let mut edge = false;
                for (dx, dy) in [(1i64, 0i64), (0, 1), (-1, 0), (0, -1)] {
                    let nx = x as i64 + dx;
                    let ny = y as i64 + dy;
                    if nx < 0 || ny < 0 || nx >= w as i64 || ny >= h as i64 {
                        continue;
                    }
                    let j = ny as usize * w + nx as usize;
                    if reference[j * 4 + 3] >= 128 && crate::bake::delta_e(c, ref_rgb(j)) > 8.0 {
                        edge = true;
                        break;
                    }
                }
                edge_map[i] = edge;
            }
        }
        let mut dilated = vec![false; w * h];
        for y in 0..h {
            for x in 0..w {
                if !edge_map[y * w + x] {
                    continue;
                }
                for dy in -1i64..=1 {
                    for dx in -1i64..=1 {
                        let nx = x as i64 + dx;
                        let ny = y as i64 + dy;
                        if nx >= 0 && ny >= 0 && nx < w as i64 && ny < h as i64 {
                            dilated[ny as usize * w + nx as usize] = true;
                        }
                    }
                }
            }
        }
        let mut edge_des = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                if !dilated[i] || actual[i] == 255 || reference[i * 4 + 3] < 128 {
                    continue;
                }
                let o = actual[i] as usize * 3;
                edge_des.push(crate::bake::delta_e(
                    [a.palette[o], a.palette[o + 1], a.palette[o + 2]],
                    ref_rgb(i),
                ));
            }
        }
        let edge_mean = if edge_des.is_empty() {
            0.0
        } else {
            edge_des.iter().sum::<f64>() / edge_des.len() as f64
        };
        let mut edge_sorted = edge_des.clone();
        edge_sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let edge_p95 = if edge_sorted.is_empty() {
            0.0
        } else {
            edge_sorted[((edge_sorted.len() - 1) as f64 * 0.95).round() as usize]
        };
        let mut specks = 0usize;
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let i = y * w + x;
                if actual[i] == 255 || reference[i * 4 + 3] < 128 {
                    continue;
                }
                let c = ref_rgb(i);
                let mut flat = true;
                for dy in -1i64..=1 {
                    for dx in -1i64..=1 {
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        let j = (y as i64 + dy) as usize * w + (x as i64 + dx) as usize;
                        if reference[j * 4 + 3] < 128 || crate::bake::delta_e(c, ref_rgb(j)) > 6.0 {
                            flat = false;
                            break;
                        }
                    }
                    if !flat {
                        break;
                    }
                }
                if !flat {
                    continue;
                }
                let mut nr = [0u8; 8];
                let mut ng = [0u8; 8];
                let mut nb = [0u8; 8];
                let mut k = 0usize;
                for dy in -1i64..=1 {
                    for dx in -1i64..=1 {
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        let j = (y as i64 + dy) as usize * w + (x as i64 + dx) as usize;
                        if actual[j] == 255 {
                            continue;
                        }
                        let o = actual[j] as usize * 3;
                        nr[k] = a.palette[o];
                        ng[k] = a.palette[o + 1];
                        nb[k] = a.palette[o + 2];
                        k += 1;
                    }
                }
                if k < 6 {
                    continue;
                }
                nr[..k].sort_unstable();
                ng[..k].sort_unstable();
                nb[..k].sort_unstable();
                let median = [nr[k / 2], ng[k / 2], nb[k / 2]];
                let o = actual[i] as usize * 3;
                if crate::bake::delta_e([a.palette[o], a.palette[o + 1], a.palette[o + 2]], median)
                    > 20.0
                {
                    specks += 1;
                }
            }
        }
        max_edge_mean = max_edge_mean.max(edge_mean);
        max_edge_p95 = max_edge_p95.max(edge_p95);
        total_specks += specks;

        let mse = sq / n.max(1) as f64;
        let mae = abs / n.max(1) as f64;
        let psnr = if mse <= 1e-9 {
            99.0
        } else {
            10.0 * (255.0f64 * 255.0 / mse).log10()
        };
        min_psnr = min_psnr.min(psnr);
        max_mae = max_mae.max(mae);
        frames.push(serde_json::json!({
            "t_ms": t,
            "psnr": psnr,
            "mae_px": mae,
            "edge_mean_de": edge_mean,
            "edge_p95_de": edge_p95,
            "specks": specks,
        }));
    }
    let out = serde_json::json!({
        "ok": true,
        "frames": frames,
        "min_psnr": min_psnr,
        "max_mae_px": max_mae,
        "mae_norm": max_mae / 255.0,
        "max_edge_mean_de": max_edge_mean,
        "max_edge_p95_de": max_edge_p95,
        "speck_count": total_specks,
    });
    crate::generate::print_json(&out)?;
    Ok(())
}

#[cfg(feature = "bake")]
fn run_bake(args: Vec<OsString>) -> Result<(), AppError> {
    use lexopt::prelude::*;
    let mut parser = lexopt::Parser::from_args(args);
    while let Some(arg) = parser.next().map_err(|e| AppError::usage(e.to_string()))? {
        match arg {
            Long("help") | Short('h') => {
                print_help();
                std::process::exit(0);
            }
            other => {
                return Err(AppError::usage(format!(
                    "unexpected bake argument {other:?}"
                )))
            }
        }
    }
    let t = Instant::now();
    bake::bake_all(400)?;
    let summary = serde_json::json!({"ok": true, "width": 400, "height": 400, "elapsed_ms": t.elapsed().as_millis() as u64});
    print_json(&summary)?;
    Ok(())
}

#[cfg(feature = "bake")]
fn run_sheet(args: Vec<OsString>) -> Result<(), AppError> {
    use lexopt::prelude::*;
    let mut parser = lexopt::Parser::from_args(args);
    let mut number = "17".to_string();
    let mut out = PathBuf::from("debug/contact-sheet.png");
    let mut seed = 0x5eed_1700u64;
    let mut spin = SpinSpec::Fixed(9500);
    let mut layout = Layout::European;
    let mut saw_number = false;
    while let Some(arg) = parser.next().map_err(|e| AppError::usage(e.to_string()))? {
        match arg {
            Long("out") | Short('o') => {
                out = PathBuf::from(
                    parser
                        .value()
                        .map_err(|e| AppError::usage(format!("--out needs a path: {e}")))?,
                )
            }
            Long("seed") => {
                seed = parse_u64(
                    &parser
                        .value()
                        .map_err(|e| AppError::usage(e.to_string()))?
                        .to_string_lossy(),
                    "--seed",
                )?
            }
            Long("spin-ms") | Long("spin_ms") => {
                let v = parser
                    .value()
                    .map_err(|e| AppError::usage(e.to_string()))?
                    .to_string_lossy()
                    .to_string();
                spin = SpinSpec::parse(&v).map_err(AppError::usage)?;
            }
            Long("layout") => {
                layout = parse_layout(
                    &parser
                        .value()
                        .map_err(|e| AppError::usage(e.to_string()))?
                        .to_string_lossy(),
                )?
            }
            Long("help") | Short('h') => {
                print_help();
                std::process::exit(0);
            }
            Value(v) => {
                if saw_number {
                    return Err(AppError::usage("unexpected extra number"));
                }
                number = v.to_string_lossy().into_owned();
                saw_number = true;
            }
            other => {
                return Err(AppError::usage(format!(
                    "unexpected sheet argument {other:?}"
                )))
            }
        }
    }
    let pocket = parse_pocket(&number, layout).map_err(AppError::usage)?;
    let t = Instant::now();
    bake::write_contact_sheet(pocket, layout, seed, spin, &out)?;
    let summary = serde_json::json!({
        "ok": true,
        "path": std::path::absolute(&out).unwrap_or(out).to_string_lossy(),
        "ms": t.elapsed().as_millis() as u64
    });
    print_json(&summary)?;
    Ok(())
}

fn main() {
    let started = Instant::now();
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let first = args.first().map(|s| s.to_string_lossy().to_string());

    let result: Result<(), AppError> = match first.as_deref() {
        Some("serve") => {
            let mut cache = None;
            let mut tmp_ttl = 600u64;
            let mut allowed = None;
            let mut i = 1;
            while i < args.len() {
                let s = args[i].to_string_lossy();
                match s.as_ref() {
                    "--cache-dir" => {
                        i += 1;
                        if i >= args.len() {
                            let e = AppError::usage("--cache-dir needs a path");
                            std::process::exit(generate::write_error_json(&e));
                        }
                        cache = Some(PathBuf::from(&args[i]));
                    }
                    "--tmp-ttl" => {
                        i += 1;
                        if i >= args.len() {
                            let e = AppError::usage("--tmp-ttl needs seconds");
                            std::process::exit(generate::write_error_json(&e));
                        }
                        tmp_ttl = args[i].to_string_lossy().parse().unwrap_or(0);
                    }
                    "--allowed-dir" => {
                        i += 1;
                        if i >= args.len() {
                            let e = AppError::usage("--allowed-dir needs a path");
                            std::process::exit(generate::write_error_json(&e));
                        }
                        allowed = Some(PathBuf::from(&args[i]));
                    }
                    "--help" | "-h" => {
                        print_help();
                        std::process::exit(0);
                    }
                    other => {
                        let e = AppError::usage(format!("unexpected serve argument {other:?}"));
                        std::process::exit(generate::write_error_json(&e));
                    }
                }
                i += 1;
            }
            let cache = cache.map(|p| std::path::absolute(&p).unwrap_or(p));
            let allowed = allowed.map(|p| std::path::absolute(&p).unwrap_or(p));
            std::process::exit(serve::serve_main(cache, tmp_ttl, allowed));
        }
        Some("warm") => run_warm(args[1..].to_vec()),
        Some("bench") => run_bench(args[1..].to_vec()),
        #[cfg(feature = "bake")]
        Some("bake") => run_bake(args[1..].to_vec()),
        #[cfg(feature = "bake")]
        Some("sheet") => run_sheet(args[1..].to_vec()),
        #[cfg(feature = "bake")]
        Some("quality") => run_quality(args[1..].to_vec()),
        #[cfg(not(feature = "bake"))]
        Some("bake") | Some("sheet") | Some("quality") => Err(AppError::usage(
            "this binary was built without the bake feature; rebuild with --features bake",
        )),
        Some("help") | Some("--help") | Some("-h") => {
            print_help();
            std::process::exit(0);
        }
        Some("--version") => {
            println!("roulette-gif {}", env!("CARGO_PKG_VERSION"));
            std::process::exit(0);
        }
        _ => match parse_gen(args) {
            Ok(opts) => generate(&opts, started).and_then(|resp| print_json(&resp)),
            Err(e) => Err(e),
        },
    };

    match result {
        Ok(()) => {}
        Err(e) => {
            std::process::exit(generate::write_error_json(&e));
        }
    }
}
