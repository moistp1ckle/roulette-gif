# Get started

You need one file: the `roulette-gif` executable. No runtime, Python or Node
install is needed for the engine itself.

## Download

<RepoLink path="/releases/latest" class="rg-button">Download the latest release</RepoLink>

Download the file for your computer:

- **Windows:** `roulette-gif-windows-x86_64.exe`
- **macOS:** `roulette-gif-macos-aarch64` (Apple silicon) or `roulette-gif-macos-x86_64` (Intel)
- **Linux:** `roulette-gif-linux-x86_64` or `roulette-gif-linux-aarch64`

Put it on your `PATH`, or call it by its full path. Check it works:

```bash
roulette-gif --version
```

::: details Build from source (optional)

```bash
cargo build --release
# Windows: target\release\roulette-gif.exe
# macOS/Linux: target/release/roulette-gif
```

The default build includes WebP and needs a C compiler. If you only want GIF,
run `cargo build --release --no-default-features`.

:::

## Your first spin

```bash
roulette-gif 17 --out spin.gif
```

That writes `spin.gif` and `spin.png`, then prints one JSON line:

```json
{"ok":true,"path":"C:\\Temp\\spin.gif","still_path":"C:\\Temp\\spin.png",
 "number":17,"color":"black","duration_ms":5500,"settle_ms":4000,
 "frames":131,"width":400,"height":400,"size_bytes":2299521,
 "gen_ms":77,"cached":false,"format":"gif"}
```

Open `spin.gif`. It shows the wheel spin and lands on 17.

On Windows, use `.\roulette-gif.exe` instead of `roulette-gif`.

Next: [put it in a Discord bot](/discord-bot).
