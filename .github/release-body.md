A small CLI that turns a roulette number into a transparent spinning GIF for
Discord bots.

## Downloads

| Platform | Architecture | File |
| --- | --- | --- |
| Windows | x86_64 | [roulette-gif-windows-x86_64.exe](https://github.com/{{REPO}}/releases/download/{{TAG}}/roulette-gif-windows-x86_64.exe) |
| Linux | x86_64 (static musl) | [roulette-gif-linux-x86_64](https://github.com/{{REPO}}/releases/download/{{TAG}}/roulette-gif-linux-x86_64) |
| Linux | arm64 | [roulette-gif-linux-aarch64](https://github.com/{{REPO}}/releases/download/{{TAG}}/roulette-gif-linux-aarch64) |
| macOS | Intel | [roulette-gif-macos-x86_64](https://github.com/{{REPO}}/releases/download/{{TAG}}/roulette-gif-macos-x86_64) |
| macOS | Apple silicon | [roulette-gif-macos-aarch64](https://github.com/{{REPO}}/releases/download/{{TAG}}/roulette-gif-macos-aarch64) |

[SHA256SUMS.txt](https://github.com/{{REPO}}/releases/download/{{TAG}}/SHA256SUMS.txt)
contains checksums for every binary and example ZIP.

## Discord bot examples

- [Python example](https://github.com/{{REPO}}/releases/download/{{TAG}}/roulette-example-python.zip)
- [Node.js example](https://github.com/{{REPO}}/releases/download/{{TAG}}/roulette-example-nodejs.zip)

## Quick start

```bash
roulette-gif 17 --out spin.gif --still-out spin.png
```

On macOS and Linux, make the binary executable first:

```bash
chmod +x roulette-gif-linux-x86_64
./roulette-gif-linux-x86_64 17 --out spin.gif --still-out spin.png
```

Full setup and CLI reference: https://github.com/{{REPO}}#readme

> Binaries are unsigned. Verify the SHA-256 checksum before running them.
