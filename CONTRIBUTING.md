# Contributing

Thanks for helping. The engine is Rust; the docs and two bot examples live in
`documentation/`.

## Setup

```bash
git clone https://github.com/moistp1ckle/roulette-gif.git
cd roulette-gif
cargo build --release
cargo test --release
```

A C compiler is needed for the default WebP feature. For a GIF-only build:

```bash
cargo build --release --no-default-features
```

## Before a pull request

```bash
cargo fmt --check
cargo test --release
python tools/golden_frames.py check
python tools/acceptance.py        # full gate, several minutes
```

If a change is meant to look identical, the decoded GIF golden must pass. If it
changes visuals, say so and update the baseline.

## Docs and examples

```bash
cd documentation
npm install
npm run dev
npm run build          # dead links fail
npm run lint:md
npm run spell
npm run gen-demo       # re-render the demo GIF and icons
```

The docs are five short pages. Keep them short, copy-paste runnable and free of
jargon. The Python and Node bots are single files; keep them that way.

The site is deployed by `.github/workflows/docs.yml`. Read
`documentation/README.md` for the one-time GitHub Pages setup.

## License

MIT. By contributing, you agree your changes are MIT-licensed.
