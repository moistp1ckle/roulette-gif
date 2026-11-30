# CLI reference

```text
roulette-gif <number> [options]
```

`<number>` is `0`–`36`, or `00` with `--layout american`. Invalid input exits `2`.

## Arguments

| Argument | Default | What it does |
|---|---|---|
| `--out PATH` | temp file | Where to write the GIF or WebP. |
| `--still-out PATH` | next to the animation | Where to write the final-frame PNG. |
| `--no-still` | off | Do not write the PNG. |
| `--format gif\|webp` | from `--out`, else `gif` | Output format. |
| `--spin-ms N` | random 4000–9500 | Spin length, or a range like `5000:8000`. |
| `--seed N` | random | Reproducible spin. |
| `--layout european\|american` | `european` | 37 pockets, or 38 with `00`. |
| `--loop once\|forever` | `once` | Loop the animation. |
| `--end-at random\|top` | `random` | Final screen position. |
| `--fps 10\|20\|25\|50` | `25` | GIF frame rate. WebP is always 25 fps. |
| `--timings` | off | Add a `timings` object to the JSON. |
| `--verbose` | off | Print details to stderr. |
| `--cache-dir DIR` | off | Cache renders. `--no-cache` bypasses it. |
| `--tmp-ttl SECS` | `600` | Delete old temp files. `0` disables cleanup. |
| `--allowed-dir DIR` | off | Keep output paths inside this directory. |
| `--webp-mode lossless\|near\|lossy` | auto | WebP only. |
| `--quality N` | auto | WebP quality, `0`–`100`. |
| `--trace PATH` | off | Write per-frame physics JSON. |

## JSON output

Every successful run prints one JSON line on stdout:

- `ok` — `true`.
- `path` — absolute path to the GIF or WebP.
- `still_path` — absolute path to the PNG, or `null` with `--no-still`.
- `number` — the pocket, or `"00"`.
- `color` — `red`, `black` or `green`.
- `duration_ms` — animation length. Includes a 1.5 s hold; wait this long before editing a Discord message.
- `settle_ms` — when the ball stops. `duration_ms = settle_ms + 1500`.
- `size_bytes`, `frames`, `width`, `height`, `gen_ms`, `cached`, `format` — file and run details.

## Exit codes

- `0` — success.
- `1` — the spin could not be written or encoded.
- `2` — bad arguments: number, flag, format conflict or path outside `--allowed-dir`.

## Notes

- `--cache-dir` is optional. Use it to reuse renders; leave it off for a simple bot.
- `serve` keeps the engine warm for very high traffic. It is not needed for a normal bot; run `roulette-gif serve --help` when you need it.
- Use `--seed` when you want the same spin again.
