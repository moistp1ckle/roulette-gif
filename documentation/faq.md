# FAQ

**The GIF does not move in Discord.**
Discord can pause GIF playback when Reduced Motion or “Automatically play GIFs”
is off. It is a client setting. The PNG still is the fallback; the bot page shows
how to swap it in.

**`roulette-gif` is not found.**
Use the full path to the binary, or add its folder to `PATH`. On Windows the
binary is `roulette-gif.exe`.

**Build from source fails.**
The default build includes WebP and needs a C compiler (MSVC Build Tools on
Windows, Xcode command-line tools on macOS, build-essential on Linux). For a
GIF-only build, run `cargo build --release --no-default-features`.

**The output is larger than I expected.**
A 4 s GIF is about 2.3 MB; a 9.5 s GIF is about 3.3 MB. Use a shorter
`--spin-ms` or `--format webp` if you need a smaller file.
