use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde::Serialize;
use serde_json::Value;

use crate::anim::{EndAt, SpinSpec};
use crate::generate::WebpMode;
use crate::generate::{cleanup_temp_files, generate, print_json, Format, GenOptions, GenResponse};
use crate::wheel::{parse_pocket, Layout};

#[derive(Serialize)]
struct ServeResponse {
    id: Value,
    #[serde(flatten)]
    inner: GenResponse,
}

#[derive(Serialize)]
struct ServeError {
    id: Value,
    ok: bool,
    error: String,
}

fn value_u64(v: Option<&Value>) -> Option<u64> {
    v.and_then(|x| {
        x.as_u64()
            .or_else(|| x.as_str().and_then(|s| s.parse::<u64>().ok()))
    })
}

fn request_options(
    v: &Value,
    default_cache: Option<&PathBuf>,
    default_ttl: u64,
    default_allowed: Option<&PathBuf>,
) -> Result<GenOptions, String> {
    let obj = v.as_object().ok_or("request must be a JSON object")?;
    let layout = match obj
        .get("layout")
        .and_then(|x| x.as_str())
        .unwrap_or("european")
    {
        "european" => Layout::European,
        "american" => Layout::American,
        other => return Err(format!("invalid layout {other:?}")),
    };
    let number = obj
        .get("number")
        .ok_or("missing \"number\"")?
        .as_str()
        .map(|s| s.to_string())
        .or_else(|| {
            obj.get("number")
                .and_then(|x| x.as_u64())
                .map(|n| n.to_string())
        })
        .ok_or("invalid \"number\"")?;
    let pocket = parse_pocket(&number, layout)?;
    let fps = value_u64(obj.get("fps")).unwrap_or(25) as u32;
    let spin = match obj.get("spin_ms") {
        None => SpinSpec::Random,
        Some(Value::String(s)) => SpinSpec::parse(s)?,
        Some(Value::Number(n)) => SpinSpec::parse(&n.to_string())?,
        Some(_) => return Err("invalid \"spin_ms\"".into()),
    };
    let end_at = match obj
        .get("end_at")
        .and_then(|x| x.as_str())
        .unwrap_or("random")
    {
        "top" => EndAt::Top,
        "random" => EndAt::Random,
        other => return Err(format!("invalid end_at {other:?}")),
    };
    let seed = value_u64(obj.get("seed"));
    let out = obj.get("out").and_then(|x| x.as_str()).map(PathBuf::from);
    let still_out = obj
        .get("still_out")
        .and_then(|x| x.as_str())
        .map(PathBuf::from);
    let no_still = obj
        .get("no_still")
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    let loop_forever = match obj.get("loop").and_then(|x| x.as_str()).unwrap_or("once") {
        "once" => false,
        "forever" => true,
        other => return Err(format!("invalid loop {other:?}")),
    };
    let cache_dir = obj
        .get("cache_dir")
        .and_then(|x| x.as_str())
        .map(PathBuf::from)
        .or_else(|| default_cache.cloned());
    let cache_dir = match cache_dir {
        Some(p) => Some(std::path::absolute(&p).unwrap_or(p)),
        None => None,
    };
    let no_cache = obj
        .get("no_cache")
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    let verbose = obj
        .get("verbose")
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    let variant = value_u64(obj.get("variant")).map(|v| v as u32);
    let ext_format = out
        .as_ref()
        .and_then(|p| match p.extension().and_then(|x| x.to_str()) {
            Some("webp") | Some("WEBP") => Some(Format::Webp),
            Some("gif") | Some("GIF") => Some(Format::Gif),
            _ => None,
        });
    let format = match obj.get("format").and_then(|x| x.as_str()) {
        Some("webp") => Some(Format::Webp),
        Some("gif") => Some(Format::Gif),
        Some(other) => return Err(format!("invalid format {other:?}")),
        None => None,
    };
    if let (Some(a), Some(b)) = (format, ext_format) {
        if a != b {
            return Err(format!(
                "format {} disagrees with out extension .{}",
                a.name(),
                b.ext()
            ));
        }
    }
    let format = format.or(ext_format).unwrap_or(Format::Gif);
    let webp_mode = match obj.get("webp_mode").and_then(|x| x.as_str()) {
        Some("lossless") => Some(WebpMode::Lossless),
        Some("near") => Some(WebpMode::Near),
        Some("lossy") => Some(WebpMode::Lossy),
        Some(other) => return Err(format!("invalid webp_mode {other:?}")),
        None => None,
    };
    let quality = value_u64(obj.get("quality")).map(|v| v.min(100) as u8);
    Ok(GenOptions {
        pocket,
        tmp_ttl: value_u64(obj.get("tmp_ttl")).unwrap_or(default_ttl),
        allowed_dir: obj
            .get("allowed_dir")
            .and_then(|x| x.as_str())
            .map(PathBuf::from)
            .or_else(|| default_allowed.cloned()),
        layout,
        fps,
        spin,
        end_at,
        trace: None,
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
        timings: obj
            .get("timings")
            .and_then(|x| x.as_bool())
            .unwrap_or(false),
    })
}

fn respond_line(
    line: &str,
    default_cache: Option<&PathBuf>,
    default_ttl: u64,
    default_allowed: Option<&PathBuf>,
    started: Instant,
) {
    let parsed: Result<Value, _> = serde_json::from_str(line);
    let id = parsed
        .as_ref()
        .ok()
        .and_then(|v| v.get("id").cloned())
        .unwrap_or(Value::Null);
    let result = match parsed {
        Ok(v) => match request_options(&v, default_cache, default_ttl, default_allowed) {
            Ok(opts) => generate(&opts, started).map(|inner| ServeResponse {
                id: id.clone(),
                inner,
            }),
            Err(e) => Err(crate::generate::AppError::usage(e)),
        },
        Err(e) => Err(crate::generate::AppError::usage(format!(
            "invalid JSON request: {e}"
        ))),
    };
    match result {
        Ok(resp) => {
            if let Err(e) = print_json(&resp) {
                eprintln!("[serve] cannot write response: {}", e.msg);
            }
        }
        Err(e) => {
            let err = ServeError {
                id,
                ok: false,
                error: e.msg,
            };
            if let Err(we) = print_json(&err) {
                eprintln!("[serve] cannot write error: {}", we.msg);
            }
        }
    }
}

pub fn serve_main(
    default_cache: Option<PathBuf>,
    default_ttl: u64,
    default_allowed: Option<PathBuf>,
) -> i32 {
    // Load the tables and spin up rayon before the first request arrives.
    if let Err(e) = crate::assets::assets() {
        eprintln!("[serve] asset error: {e}");
        return 1;
    }
    let n = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    let _ = rayon::ThreadPoolBuilder::new()
        .num_threads(n)
        .build_global();
    use rayon::prelude::*;
    (0..n).into_par_iter().for_each(|_| ());

    let workers = n.clamp(2, 4);
    let (tx, rx) = mpsc::channel::<(String, Instant)>();
    let rx = Arc::new(Mutex::new(rx));
    let mut handles = Vec::new();
    for _ in 0..workers {
        let rx: Arc<Mutex<Receiver<(String, Instant)>>> = Arc::clone(&rx);
        let cache = default_cache.clone();
        let allowed = default_allowed.clone();
        handles.push(std::thread::spawn(move || loop {
            let job = {
                let guard = rx.lock().unwrap();
                guard.recv()
            };
            match job {
                Ok((line, started)) => respond_line(
                    &line,
                    cache.as_ref(),
                    default_ttl,
                    allowed.as_ref(),
                    started,
                ),
                Err(_) => break,
            }
        }));
    }
    drop(rx);

    if default_ttl > 0 {
        let interval = std::env::var("ROULETTE_TTL_INTERVAL_SECS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(60)
            .max(1);
        std::thread::spawn(move || loop {
            std::thread::sleep(std::time::Duration::from_secs(interval));
            cleanup_temp_files(default_ttl, &[]);
        });
    }

    let stdin = std::io::stdin();
    let mut lock = stdin.lock();
    let mut line = String::new();
    loop {
        line.clear();
        match lock.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let started = Instant::now();
                if tx.send((trimmed.to_string(), started)).is_err() {
                    break;
                }
            }
            Err(e) => {
                eprintln!("[serve] stdin error: {e}");
                break;
            }
        }
    }
    drop(tx);
    for h in handles {
        let _ = h.join();
    }
    let _ = std::io::stdout().flush();
    0
}
