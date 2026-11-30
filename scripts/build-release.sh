#!/usr/bin/env sh
# Build a release binary for the machine you are on.
# For all five platform binaries, push a v* tag and let GitHub Actions build them.
set -eu

root="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
cd "$root"

cargo build --release --locked

os="$(uname -s | tr '[:upper:]' '[:lower:]')"
arch="$(uname -m)"
case "$os" in
  linux) os="linux" ;;
  darwin) os="macos" ;;
  *) echo "Unsupported OS: $os" >&2; exit 2 ;;
esac
case "$arch" in
  x86_64|amd64) arch="x86_64" ;;
  arm64|aarch64) arch="aarch64" ;;
  *) echo "Unsupported architecture: $arch" >&2; exit 2 ;;
esac

asset="roulette-gif-${os}-${arch}"
mkdir -p dist
cp "target/release/roulette-gif" "dist/$asset"
if command -v sha256sum >/dev/null 2>&1; then
  (cd dist && sha256sum "$asset" > "$asset.sha256")
else
  (cd dist && shasum -a 256 "$asset" > "$asset.sha256")
fi
printf 'Created dist/%s and dist/%s.sha256\n' "$asset" "$asset"
printf 'For all platforms, push a v* tag (release.bat v0.1.0 on Windows).\n'
