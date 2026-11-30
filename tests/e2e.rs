//! End-to-end tests: independent GIF decoding, physics/trace contract,
//! landing checks, determinism, transparency and CLI errors.

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

const EUROPEAN: [&str; 37] = [
    "0", "32", "15", "19", "4", "21", "2", "25", "17", "34", "6", "27", "13", "36", "11", "30",
    "8", "23", "10", "5", "24", "16", "33", "1", "20", "14", "31", "9", "22", "18", "29", "7",
    "28", "12", "35", "3", "26",
];
const AMERICAN: [&str; 38] = [
    "0", "28", "9", "26", "30", "11", "7", "20", "32", "17", "5", "22", "34", "15", "3", "24",
    "36", "13", "1", "00", "27", "10", "25", "29", "12", "8", "19", "31", "18", "6", "21", "33",
    "16", "4", "23", "35", "14", "2",
];

fn exe() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_roulette-gif"))
}

fn temp_dir() -> PathBuf {
    let d = std::env::temp_dir().join(format!("roulette-gif-e2e-{}", std::process::id()));
    fs::create_dir_all(&d).unwrap();
    d
}

fn run_raw(args: &[&str]) -> std::process::Output {
    Command::new(exe())
        .args(args)
        .output()
        .expect("spawn roulette-gif")
}

fn run(args: &[&str]) -> std::process::Output {
    let mut full: Vec<&str> = vec!["--format", "gif"];
    full.extend_from_slice(args);
    run_raw(&full)
}

fn parse_kv(stderr: &str, prefix: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for line in stderr.lines() {
        if let Some(rest) = line.strip_prefix(prefix) {
            for part in rest.split_whitespace() {
                if let Some((k, v)) = part.split_once('=') {
                    out.insert(k.to_string(), v.to_string());
                }
            }
        }
    }
    out
}

fn num(map: &HashMap<String, String>, key: &str) -> f64 {
    map.get(key)
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| panic!("missing numeric {key}"))
}

struct DecodedGif {
    width: usize,
    height: usize,
    frames: usize,
    delay_ms: u32,
    last: Vec<u8>,
    bytes: Vec<u8>,
    first_full: bool,
    delta_disposal_ok: bool,
}

fn decode_gif(path: &Path) -> DecodedGif {
    let bytes = fs::read(path).unwrap();
    let file = fs::File::open(path).unwrap();
    let mut opts = gif::DecodeOptions::new();
    opts.set_color_output(gif::ColorOutput::RGBA);
    let mut decoder = opts.read_info(file).unwrap();
    let width = decoder.width() as usize;
    let height = decoder.height() as usize;
    let mut canvas = vec![0u8; width * height * 4];
    let mut frames = 0usize;
    let mut delay_ms = 0u32;
    let mut first_full = false;
    let mut delta_disposal_ok = true;
    while let Some(frame) = decoder.read_next_frame().unwrap() {
        if frames == 0 {
            first_full = frame.width as usize == width
                && frame.height as usize == height
                && frame.left == 0
                && frame.top == 0;
        }
        if frames > 0 && frame.dispose != gif::DisposalMethod::Keep {
            delta_disposal_ok = false;
        }
        frames += 1;
        delay_ms += frame.delay as u32 * 10;
        let fw = frame.width as usize;
        let fh = frame.height as usize;
        let left = frame.left as usize;
        let top = frame.top as usize;
        for y in 0..fh {
            for x in 0..fw {
                let si = (y * fw + x) * 4;
                let a = frame.buffer[si + 3];
                if a == 0 {
                    continue;
                }
                let di = ((top + y) * width + (left + x)) * 4;
                canvas[di..di + 4].copy_from_slice(&frame.buffer[si..si + 4]);
            }
        }
        if frame.dispose == gif::DisposalMethod::Background {
            for y in 0..fh {
                for x in 0..fw {
                    let di = ((top + y) * width + (left + x)) * 4;
                    canvas[di..di + 4].fill(0);
                }
            }
        }
    }
    DecodedGif {
        width,
        height,
        frames,
        delay_ms,
        last: canvas,
        bytes,
        first_full,
        delta_disposal_ok,
    }
}

fn decode_png(path: &Path) -> (u32, u32, Vec<u8>) {
    let file = fs::File::open(path).unwrap();
    let decoder = png::Decoder::new(std::io::BufReader::new(file));
    let mut reader = decoder.read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).unwrap();
    buf.truncate(info.buffer_size());
    (info.width, info.height, buf)
}

fn is_ball_colour(p: &[u8]) -> bool {
    let (r, g, b) = (p[0] as i32, p[1] as i32, p[2] as i32);
    r >= 205 && g >= 200 && b >= 180 && r.max(g).max(b) - r.min(g).min(b) <= 48
}

fn find_ball(canvas: &[u8], w: usize, h: usize) -> Option<(f64, f64, usize)> {
    let cx = w as f64 * 0.5;
    let cy = h as f64 * 0.5;
    let mut seen = vec![false; w * h];
    let mut best: Option<(usize, f64, f64)> = None;
    for y in 0..h {
        for x in 0..w {
            let dx = x as f64 + 0.5 - cx;
            let dy = y as f64 + 0.5 - cy;
            let rr = (dx * dx + dy * dy).sqrt();
            if !(105.0..=145.0).contains(&rr) || seen[y * w + x] {
                continue;
            }
            let p = &canvas[(y * w + x) * 4..(y * w + x) * 4 + 4];
            if !is_ball_colour(p) {
                continue;
            }
            let mut q = VecDeque::new();
            q.push_back((x, y));
            seen[y * w + x] = true;
            let mut area = 0usize;
            let mut sx = 0f64;
            let mut sy = 0f64;
            while let Some((px, py)) = q.pop_front() {
                area += 1;
                sx += px as f64 + 0.5;
                sy += py as f64 + 0.5;
                for (nx, ny) in [
                    (px.wrapping_sub(1), py),
                    (px + 1, py),
                    (px, py.wrapping_sub(1)),
                    (px, py + 1),
                ] {
                    if nx >= w || ny >= h {
                        continue;
                    }
                    let ni = ny * w + nx;
                    if seen[ni] {
                        continue;
                    }
                    let np = &canvas[ni * 4..ni * 4 + 4];
                    if is_ball_colour(np) {
                        seen[ni] = true;
                        q.push_back((nx, ny));
                    }
                }
            }
            if area > 15 {
                match best {
                    Some((a, _, _)) if a >= area => {}
                    _ => best = Some((area, sx / area as f64, sy / area as f64)),
                }
            }
        }
    }
    best.map(|(a, x, y)| (x, y, a))
}

fn angle_err(a: f64, b: f64) -> f64 {
    let mut d = (a - b).rem_euclid(360.0);
    if d > 180.0 {
        d -= 360.0;
    }
    d.abs()
}

fn check_pocket(layout: &[&str], pocket: &str, seed: u64, idx: usize, fps: u32) {
    let dir = temp_dir();
    let layout_name = if layout.len() == 38 {
        "american"
    } else {
        "european"
    };
    let out = dir.join(format!("{layout_name}-{pocket}-{fps}.gif"));
    let seed_s = seed.to_string();
    let fps_s = fps.to_string();
    let mut args = vec![
        pocket,
        "--layout",
        layout_name,
        "--seed",
        &seed_s,
        "--no-cache",
        "--out",
        out.to_str().unwrap(),
        "--verbose",
    ];
    if fps != 25 {
        args.push("--fps");
        args.push(&fps_s);
    }
    let output = run(&args);
    assert!(
        output.status.success(),
        "{} {} {}fps failed: {}",
        layout_name,
        pocket,
        fps,
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(stdout.lines().count(), 1);
    let json: Value = serde_json::from_str(stdout.trim()).unwrap();
    assert_eq!(json["ok"], true);
    if pocket == "00" {
        assert_eq!(json["number"], "00");
    } else {
        assert_eq!(
            json["number"].as_u64().unwrap(),
            pocket.parse::<u64>().unwrap()
        );
    }
    let size = json["size_bytes"].as_u64().unwrap();
    assert!(size <= 4_000_000, "size {size} exceeds 4 MB");
    let settle = json["settle_ms"].as_u64().unwrap() as u32;
    let duration = json["duration_ms"].as_u64().unwrap() as u32;
    assert!((4000..=9500).contains(&settle), "settle {settle}");
    assert_eq!(
        duration,
        settle + 1500,
        "duration {duration} settle {settle}"
    );
    let frames = json["frames"].as_u64().unwrap() as usize;
    let path = json["path"].as_str().unwrap();
    let gif = decode_gif(Path::new(path));
    assert_eq!(gif.width, 400);
    assert_eq!(gif.height, 400);
    assert_eq!(gif.frames, frames);
    assert_eq!(gif.delay_ms, duration);
    assert!(gif.first_full, "frame 0 must be full canvas");
    assert!(gif.delta_disposal_ok, "delta frames must be disposal 1");
    assert_eq!(&gif.last[0..4], &[0, 0, 0, 0]);
    assert_eq!(&gif.last[(400 * 400 - 1) * 4..400 * 400 * 4], &[0, 0, 0, 0]);

    let stderr = String::from_utf8_lossy(&output.stderr);
    let meta = parse_kv(&stderr, "META ");
    let final_hold_wheel = num(&meta, "final_hold_wheel_deg");
    let final_hold_ball = num(&meta, "final_hold_ball_deg");
    let (bx, by, area) = find_ball(&gif.last, 400, 400)
        .unwrap_or_else(|| panic!("{layout_name} {pocket}: ball not found"));
    assert!(
        area >= 25,
        "{layout_name} {pocket}: ball blob too small {area}"
    );
    let ang = (by - 200.0)
        .atan2(bx - 200.0)
        .to_degrees()
        .rem_euclid(360.0);
    let rad = ((bx - 200.0).powi(2) + (by - 200.0).powi(2)).sqrt();
    assert!((118.0..=132.0).contains(&rad), "ball radius {rad}");
    assert!(
        angle_err(ang, final_hold_ball) < 2.0,
        "ball {ang} meta {final_hold_ball}"
    );
    let rel = (ang - final_hold_wheel).rem_euclid(360.0);
    let slot = 360.0 / layout.len() as f64;
    let detected = (((rel + 90.0) / slot).round() as i64).rem_euclid(layout.len() as i64) as usize;
    assert_eq!(
        detected, idx,
        "{layout_name} {pocket}: ball angle {ang}, final wheel {final_hold_wheel}, rel {rel}"
    );
    let _ = fs::remove_file(&out);
}

#[test]
fn all_european_numbers_land_in_the_right_pocket() {
    for (i, pocket) in EUROPEAN.iter().enumerate() {
        check_pocket(&EUROPEAN, pocket, 0x5eed_0000 + i as u64 * 7919, i, 25);
    }
}

#[test]
fn all_american_numbers_land_in_the_right_pocket() {
    for (i, pocket) in AMERICAN.iter().enumerate() {
        check_pocket(&AMERICAN, pocket, 0xa2e0_0000 + i as u64 * 104_729, i, 25);
    }
}

#[test]
fn fifty_fps_is_valid_and_lands_correctly() {
    check_pocket(&EUROPEAN, "17", 0x50f0_50f0, 8, 50);
}

#[test]
fn seeded_output_is_byte_identical_and_unseeded_differs() {
    let dir = temp_dir();
    let a = dir.join("seed-a.gif");
    let b = dir.join("seed-b.gif");
    let c = dir.join("seed-c.gif");
    let d = dir.join("seed-d.gif");
    for (path, seed) in [(&a, "12345"), (&b, "12345")] {
        let o = run(&[
            "7",
            "--seed",
            seed,
            "--no-cache",
            "--out",
            path.to_str().unwrap(),
        ]);
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    }
    assert_eq!(fs::read(&a).unwrap(), fs::read(&b).unwrap());
    let o = run(&["7", "--no-cache", "--out", c.to_str().unwrap()]);
    assert!(o.status.success());
    let o = run(&["7", "--no-cache", "--out", d.to_str().unwrap()]);
    assert!(o.status.success());
    assert_ne!(fs::read(&c).unwrap(), fs::read(&d).unwrap());
    for p in [a, b, c, d] {
        let _ = fs::remove_file(p);
    }
}

#[test]
fn spin_controls_settle_and_delays() {
    let dir = temp_dir();
    for (arg, lo, hi) in [
        ("4000", 4000, 4000),
        ("9500", 9500, 9500),
        ("5000:7000", 5000, 7000),
    ] {
        let out = dir.join(format!("spin-{}.gif", arg.replace(':', "_")));
        let o = run(&[
            "7",
            "--spin-ms",
            arg,
            "--seed",
            "42",
            "--no-cache",
            "--out",
            out.to_str().unwrap(),
            "--verbose",
        ]);
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        let v: Value = serde_json::from_str(String::from_utf8(o.stdout).unwrap().trim()).unwrap();
        let settle = v["settle_ms"].as_u64().unwrap() as u32;
        assert!((lo..=hi).contains(&settle), "spin {arg} -> settle {settle}");
        assert_eq!(v["duration_ms"].as_u64().unwrap() as u32, settle + 1500);
        assert!(v["size_bytes"].as_u64().unwrap() <= 4_000_000);
        let gif = decode_gif(&out);
        assert_eq!(gif.delay_ms, settle + 1500);
        let _ = fs::remove_file(out);
    }
}

#[test]
fn trace_contract_and_hold_are_exact() {
    let dir = temp_dir();
    let out = dir.join("trace.gif");
    let trace_path = dir.join("trace.json");
    let o = run(&[
        "7",
        "--spin-ms",
        "7000",
        "--seed",
        "123",
        "--end-at",
        "top",
        "--no-cache",
        "--trace",
        trace_path.to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
    ]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let trace: Value = serde_json::from_slice(&fs::read(&trace_path).unwrap()).unwrap();
    assert_eq!(trace["ok"], true);
    assert_eq!(trace["settle_ms"], 7000);
    assert_eq!(trace["duration_ms"], 8500);
    assert_eq!(trace["end_at"], "top");
    let frames = trace["frames"].as_array().unwrap();
    assert!(frames.len() > 100);
    let sum: u64 = frames
        .iter()
        .map(|f| f["delay_cs"].as_u64().unwrap() * 10)
        .sum();
    assert_eq!(sum, 8500);
    let gif = decode_gif(&out);
    assert_eq!(gif.frames, frames.len());
    let settle = trace["metrics"]["settle_ms"].as_u64().unwrap();
    let target = trace["target_deg"].as_f64().unwrap();
    let mut last_rel = None;
    let mut final_abs = 0.0;
    for f in frames {
        let t = f["t_ms"].as_u64().unwrap();
        if t >= settle {
            let rel = f["ball_wheel_deg"].as_f64().unwrap();
            if let Some(prev) = last_rel {
                assert!(angle_err(prev, rel) < 0.1, "wheel-frame angle moved");
            }
            last_rel = Some(rel);
            final_abs = f["ball_deg"].as_f64().unwrap();
            assert!(f["phase"] == "rest");
        }
        let phase = f["phase"].as_str().unwrap();
        if phase == "rest" || phase == "jiggle" {
            assert!((f["radius"].as_f64().unwrap() - 125.0).abs() <= 2.0);
        } else {
            let radius = f["radius"].as_f64().unwrap();
            assert!((120.0..=184.0).contains(&radius));
        }
        assert!(!phase.is_empty());
    }
    assert!(angle_err(last_rel.unwrap(), target) < 0.1);
    assert!(angle_err(final_abs, 270.0) < 0.1);
    let _ = fs::remove_file(out);
    let _ = fs::remove_file(trace_path);
}

#[test]
fn rev5_pacing_contract_is_visible_in_trace() {
    let dir = temp_dir();
    for spin in [4000u32, 9500] {
        let out = dir.join(format!("pacing-{spin}.gif"));
        let trace_path = dir.join(format!("pacing-{spin}.json"));
        let spin_s = spin.to_string();
        let o = run(&[
            "7",
            "--spin-ms",
            &spin_s,
            "--seed",
            "321",
            "--no-cache",
            "--trace",
            trace_path.to_str().unwrap(),
            "--out",
            out.to_str().unwrap(),
        ]);
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        let trace: Value = serde_json::from_slice(&fs::read(&trace_path).unwrap()).unwrap();
        let m = &trace["metrics"];
        let f = |key: &str| {
            m[key]
                .as_f64()
                .unwrap_or_else(|| panic!("missing metric {key}: {m:?}"))
        };
        let expected_tail = ((spin as f64 * 0.4).clamp(2200.0, 4000.0) as f64).round();
        assert!((f("tail_ms") - expected_tail).abs() <= 120.0, "{m:?}");
        assert!((f("track_ms") - (spin as f64 - f("tail_ms"))).abs() < 250.0);
        assert!((1.0..=1.3).contains(&f("w0")), "{m:?}");
        assert!((0.55..=0.70).contains(&f("w_drop")), "{m:?}");
        assert!((1.5..=10.0).contains(&f("track_revs")), "{m:?}");
        assert!(f("first_lap_ms") >= 750.0, "{m:?}");
        let last_min = if f("track_ms") < 1950.0 {
            1150.0
        } else {
            1400.0
        };
        assert!((last_min..=1800.0).contains(&f("last_lap_ms")), "{m:?}");
        assert!((700.0..=1000.0).contains(&f("drop_ms")), "{m:?}");
        assert!((1.0..=1.15).contains(&f("drop_rise")), "{m:?}");
        assert!((15.0..=40.0).contains(&f("u0_ppf")), "{m:?}");
        assert!(f("u1_ppf") <= 26.0, "{m:?}");
        assert!(f("u1_ppf") <= f("u0_ppf") * 0.65 + 1e-9, "{m:?}");
        assert!((4.0..=6.0).contains(&f("hops")), "{m:?}");
        assert!((500.0..=900.0).contains(&f("hop_ms")), "{m:?}");
        assert!((299.0..=421.0).contains(&f("hop_first_ms")), "{m:?}");
        assert!((1000.0..=2810.0).contains(&f("roll_ms")), "{m:?}");
        assert!((3.15..=8.05).contains(&f("roll_v0_ppf")), "{m:?}");
        assert!((0.9..=8.5).contains(&f("roll_decel")), "{m:?}");
        assert!(f("last800_ppf") <= 8.25, "{m:?}");
        assert!(f("last3_ms") >= 600.0, "{m:?}");
        assert!((8.0..=20.0).contains(&f("d_pockets")), "{m:?}");
        assert!((0.08..=0.13).contains(&f("wheel_v0")), "{m:?}");
        assert_eq!(f("wheel_end_rev_s"), 0.0);
        assert!(
            (f("wheel_stop_ms") - (spin as f64 - 500.0)).abs() <= 40.0,
            "{m:?}"
        );
        assert!(
            f("wheel_stop_ms") - f("wheel_brake_start_ms") >= 190.0,
            "{m:?}"
        );
        assert!(f("wheel_brake_start_ms") + 1.0 >= f("track_ms"), "{m:?}");
        if m["teetered"].as_bool() == Some(true) {
            assert!((250.0..=450.0).contains(&f("teeter_ms")), "{m:?}");
        } else {
            assert_eq!(f("teeter_ms"), 0.0);
        }
        let frames = trace["frames"].as_array().unwrap();
        let settle = trace["settle_ms"].as_u64().unwrap();
        let stop = settle as f64 - 500.0;
        let mut still_angle = None;
        for f in frames {
            if f["t_ms"].as_f64().unwrap() >= stop - 1.0 {
                let ang = f["wheel_deg"].as_f64().unwrap();
                if let Some(first) = still_angle {
                    assert!(
                        angle_err(first, ang) < 0.05,
                        "wheel still after stop: {ang} vs {first}"
                    );
                } else {
                    still_angle = Some(ang);
                }
            }
        }
        let last = frames.last().unwrap();
        assert_eq!(last["t_ms"].as_u64().unwrap(), settle + 1200);
        assert_eq!(last["phase"], "rest");
        assert_eq!(last["delay_cs"].as_u64().unwrap(), 30);
        let _ = fs::remove_file(out);
        let _ = fs::remove_file(trace_path);
    }
}

#[test]
fn default_end_at_is_random() {
    let dir = temp_dir();
    let out = dir.join("random.gif");
    let o = run(&[
        "7",
        "--seed",
        "99",
        "--no-cache",
        "--out",
        out.to_str().unwrap(),
        "--verbose",
    ]);
    assert!(o.status.success());
    let stderr = String::from_utf8_lossy(&o.stderr);
    let metrics = parse_kv(&stderr, "METRICS ");
    assert_eq!(metrics.get("end_at").map(String::as_str), Some("random"));
    let _ = fs::remove_file(out);
}

#[test]
fn loop_forever_writes_netscape_extension() {
    let dir = temp_dir();
    let out = dir.join("forever.gif");
    let o = run(&[
        "17",
        "--loop",
        "forever",
        "--no-cache",
        "--out",
        out.to_str().unwrap(),
    ]);
    assert!(o.status.success());
    let gif = decode_gif(&out);
    assert!(gif.bytes.windows(11).any(|w| w == b"NETSCAPE2.0"));
    let _ = fs::remove_file(out);
}

#[test]
fn fixed_400_contract() {
    let dir = temp_dir();
    let out = dir.join("fixed-size.gif");
    let still = dir.join("fixed-size.png");
    let o = run(&[
        "7",
        "--seed",
        "77",
        "--spin-ms",
        "4000",
        "--no-cache",
        "--out",
        out.to_str().unwrap(),
        "--still-out",
        still.to_str().unwrap(),
    ]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let v: Value = serde_json::from_str(String::from_utf8(o.stdout).unwrap().trim()).unwrap();
    assert_eq!(v["width"].as_u64().unwrap(), 400);
    assert_eq!(v["height"].as_u64().unwrap(), 400);
    assert!(v["size_bytes"].as_u64().unwrap() <= 4_000_000);
    assert!(v.get("frame_delay_cs").is_none());
    assert!(v.get("bake_ms").is_none());
    assert!(v.get("max_bytes").is_none());
    assert_eq!(v["format"], "gif");
    let gif = decode_gif(&out);
    assert_eq!((gif.width, gif.height), (400, 400));
    let png = decode_png(&still);
    assert_eq!((png.0, png.1), (400, 400));
    let _ = fs::remove_file(out);
    let _ = fs::remove_file(still);

    for args in [
        vec!["7", "--size", "256"],
        vec!["7", "--sizes", "400"],
        vec!["7", "--asset-cache", "tmp"],
        vec!["7", "--no-asset-cache"],
        vec!["7", "--max-bytes", "1000"],
    ] {
        let o = run(&args);
        assert_eq!(o.status.code(), Some(2), "args {args:?}");
        let v: Value = serde_json::from_str(String::from_utf8(o.stdout).unwrap().trim()).unwrap();
        assert_eq!(v["ok"], false);
    }
}

#[test]
fn gif_is_default_and_timings_are_opt_in() {
    let o = run_raw(&["7", "--seed", "5", "--spin-ms", "4000", "--no-cache"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let v: Value = serde_json::from_str(String::from_utf8(o.stdout).unwrap().trim()).unwrap();
    assert_eq!(v["format"], "gif");
    let path = std::path::PathBuf::from(v["path"].as_str().unwrap());
    assert_eq!(path.extension().and_then(|e| e.to_str()), Some("gif"));
    assert_eq!(&fs::read(&path).unwrap()[0..6], b"GIF89a");
    assert!(v.get("timings").is_none());
    let _ = fs::remove_file(&path);
    let _ = fs::remove_file(path.with_extension("png"));

    let dir = temp_dir();
    let out = dir.join("timed.gif");
    let o = run_raw(&[
        "7",
        "--seed",
        "5",
        "--spin-ms",
        "4000",
        "--no-cache",
        "--timings",
        "--out",
        out.to_str().unwrap(),
    ]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let v: Value = serde_json::from_str(String::from_utf8(o.stdout).unwrap().trim()).unwrap();
    let t = v.get("timings").expect("timings object");
    for key in [
        "startup_ms",
        "sim_ms",
        "render_ms",
        "quantize_ms",
        "diff_ms",
        "lzw_ms",
        "container_ms",
        "write_ms",
        "still_ms",
        "total_ms",
    ] {
        assert!(
            t.get(key).and_then(|x| x.as_f64()).is_some(),
            "missing {key}: {t}"
        );
    }
    assert!(t["total_ms"].as_f64().unwrap() > 0.0);
    let _ = fs::remove_file(&out);
    let _ = fs::remove_file(out.with_extension("png"));
}

#[test]
fn webp_is_opt_in_and_format_inference_works() {
    let dir = temp_dir();
    let out = dir.join("default.webp");
    let o = run_raw(&[
        "7",
        "--seed",
        "77",
        "--spin-ms",
        "4000",
        "--no-cache",
        "--out",
        out.to_str().unwrap(),
    ]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let v: Value = serde_json::from_str(String::from_utf8(o.stdout).unwrap().trim()).unwrap();
    assert_eq!(v["format"], "webp");
    assert_eq!(v["width"].as_u64().unwrap(), 400);
    let bytes = fs::read(&out).unwrap();
    assert_eq!(&bytes[0..4], b"RIFF");
    assert_eq!(&bytes[8..12], b"WEBP");
    let _ = fs::remove_file(&out);
    let _ = fs::remove_file(out.with_extension("png"));

    let explicit = dir.join("explicit.bin");
    let o = run_raw(&[
        "7",
        "--seed",
        "77",
        "--spin-ms",
        "4000",
        "--no-cache",
        "--format",
        "webp",
        "--out",
        explicit.to_str().unwrap(),
    ]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let v: Value = serde_json::from_str(String::from_utf8(o.stdout).unwrap().trim()).unwrap();
    assert_eq!(v["format"], "webp");
    let bytes = fs::read(&explicit).unwrap();
    assert_eq!(&bytes[0..4], b"RIFF");
    let _ = fs::remove_file(&explicit);
    let _ = fs::remove_file(explicit.with_extension("png"));

    let conflict = dir.join("conflict.webp");
    let o = run_raw(&["7", "--format", "gif", "--out", conflict.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(2));
    let v: Value = serde_json::from_str(String::from_utf8(o.stdout).unwrap().trim()).unwrap();
    assert_eq!(v["ok"], false);
}

#[test]
fn allowed_dir_confines_outputs() {
    let dir = temp_dir();
    let allowed = dir.join("allowed");
    fs::create_dir_all(&allowed).unwrap();
    let inside = allowed.join("inside.gif");
    let o = run(&[
        "7",
        "--spin-ms",
        "4000",
        "--seed",
        "9",
        "--no-cache",
        "--allowed-dir",
        allowed.to_str().unwrap(),
        "--out",
        inside.to_str().unwrap(),
    ]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let outside = dir.join("outside.gif");
    let o = run(&[
        "7",
        "--spin-ms",
        "4000",
        "--seed",
        "9",
        "--no-cache",
        "--allowed-dir",
        allowed.to_str().unwrap(),
        "--out",
        outside.to_str().unwrap(),
    ]);
    assert_eq!(o.status.code(), Some(2));
    let v: Value = serde_json::from_str(String::from_utf8(o.stdout).unwrap().trim()).unwrap();
    assert_eq!(v["ok"], false);
    assert!(!outside.exists());
    let _ = fs::remove_file(inside);
}

#[test]
fn invalid_input_is_json_and_exit_code_2() {
    for args in [
        vec!["37"],
        vec!["00"],
        vec!["--layout", "european", "00"],
        vec!["17", "--fps", "30"],
        vec!["17", "--duration-ms", "6500"],
        vec!["17", "--spin-ms", "3999"],
        vec!["17", "--spin-ms", "9501"],
        vec!["17", "--spin-ms", "6000:5000"],
        vec!["17", "--layout", "martian"],
        vec!["17", "--end-at", "sideways"],
    ] {
        let o = run(&args);
        assert_eq!(o.status.code(), Some(2), "args {args:?}");
        let stdout = String::from_utf8(o.stdout).unwrap();
        assert_eq!(stdout.lines().count(), 1);
        let v: Value = serde_json::from_str(stdout.trim()).unwrap();
        assert_eq!(v["ok"], false);
        assert!(v["error"].as_str().unwrap_or("").len() > 4);
    }
}

#[test]
fn ffprobe_can_parse_a_generated_gif() {
    let dir = temp_dir();
    let out = dir.join("probe.gif");
    let o = run(&[
        "17",
        "--seed",
        "9",
        "--spin-ms",
        "5000",
        "--no-cache",
        "--out",
        out.to_str().unwrap(),
    ]);
    assert!(o.status.success());
    let probe = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=width,height,duration",
            "-of",
            "default=noprint_wrappers=1",
        ])
        .arg(&out)
        .output();
    if let Ok(p) = probe {
        assert!(
            p.status.success(),
            "ffprobe failed: {}",
            String::from_utf8_lossy(&p.stderr)
        );
        let text = String::from_utf8_lossy(&p.stdout);
        assert!(text.contains("width=400"), "{text}");
        assert!(text.contains("height=400"), "{text}");
        assert!(text.contains("duration="), "{text}");
    }
    let _ = fs::remove_file(out);
}

#[test]
fn still_png_is_rgba_and_matches_last_frame() {
    let dir = temp_dir();
    let out = dir.join("still.gif");
    let png_path = dir.join("still.png");
    let _ = fs::remove_file(&png_path);
    let o = run(&[
        "7",
        "--spin-ms",
        "4000",
        "--seed",
        "555",
        "--no-cache",
        "--out",
        out.to_str().unwrap(),
    ]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let json: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(
        json["still_path"].as_str().unwrap(),
        png_path.to_string_lossy()
    );
    assert!(png_path.is_file());
    assert!(fs::metadata(&png_path).unwrap().len() <= 200_000);
    let (w, h, rgba) = decode_png(&png_path);
    assert_eq!((w, h), (400, 400));
    assert_eq!(rgba.len(), 400 * 400 * 4);
    for corner in [0usize, 399, 399 * 400, 399 * 400 + 399] {
        assert_eq!(rgba[corner * 4 + 3], 0, "corner alpha");
    }
    let gif = decode_gif(&out);
    let mut total = 0u64;
    let mut n = 0u64;
    for y in (0..400).step_by(2) {
        for x in (0..400).step_by(2) {
            let dx = x as f64 + 0.5 - 200.0;
            let dy = y as f64 + 0.5 - 200.0;
            if dx * dx + dy * dy > 200.0 * 200.0 {
                continue;
            }
            let i = (y * 400 + x) * 4;
            for c in 0..3 {
                total += (gif.last[i + c] as i32 - rgba[i + c] as i32).unsigned_abs() as u64;
                n += 1;
            }
        }
    }
    let mae = total as f64 / n as f64;
    assert!(mae <= 4.0, "still/GIF MAE {mae:.2}");
    let _ = fs::remove_file(&out);
    let _ = fs::remove_file(&png_path);

    let out2 = dir.join("nostill.gif");
    let _ = fs::remove_file(dir.join("nostill.png"));
    let o2 = run(&[
        "7",
        "--spin-ms",
        "4000",
        "--seed",
        "555",
        "--no-cache",
        "--no-still",
        "--out",
        out2.to_str().unwrap(),
    ]);
    assert!(o2.status.success());
    let j2: Value = serde_json::from_slice(&o2.stdout).unwrap();
    assert!(j2["still_path"].is_null());
    assert!(!dir.join("nostill.png").exists());
    let _ = fs::remove_file(&out2);
}

#[test]
fn fixed_screen_directions_in_trace() {
    let dir = temp_dir();
    let out = dir.join("dir.gif");
    let trace_path = dir.join("dir.json");
    let o = run(&[
        "7",
        "--spin-ms",
        "7000",
        "--seed",
        "91",
        "--no-cache",
        "--trace",
        trace_path.to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
    ]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let trace: Value = serde_json::from_slice(&fs::read(&trace_path).unwrap()).unwrap();
    let settle = trace["settle_ms"].as_u64().unwrap() as f64;
    let frames = trace["frames"].as_array().unwrap();
    let mut prev_ball: Option<f64> = None;
    let mut prev_wheel: Option<f64> = None;
    for f in frames {
        let t = f["t_ms"].as_f64().unwrap();
        let phase = f["phase"].as_str().unwrap();
        let ball = f["ball_deg"].as_f64().unwrap();
        let wheel = f["wheel_deg"].as_f64().unwrap();
        if let Some(p) = prev_ball {
            if matches!(phase, "track" | "drop" | "hop") {
                let d = (ball - p + 540.0).rem_euclid(360.0) - 180.0;
                assert!(d > 0.0, "ball reversed at {t}ms by {d:.2}deg");
            }
        }
        if let Some(p) = prev_wheel {
            if t < settle - 501.0 {
                let d = (wheel - p + 540.0).rem_euclid(360.0) - 180.0;
                assert!(d < 0.0, "wheel reversed at {t}ms by {d:.2}deg");
            }
        }
        prev_ball = Some(ball);
        prev_wheel = Some(wheel);
    }
    let _ = fs::remove_file(&out);
    let _ = fs::remove_file(&trace_path);
}
