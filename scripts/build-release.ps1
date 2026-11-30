param(
  [string]$Version = "dev"
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$dist = Join-Path $root "dist"
$exe = Join-Path $root "target\release\roulette-gif.exe"
$asset = "roulette-gif-windows-x86_64.exe"

Push-Location $root
try {
  if ($Version -eq "dev") {
    $cargoVersion = (Select-String -Path "Cargo.toml" -Pattern '^version = "([^"]+)"').Matches.Groups[1].Value
    if ($cargoVersion) { $Version = $cargoVersion }
  }
  $Version = $Version.TrimStart("v", "V")

  Write-Host "Building Windows release $Version..."
  cargo build --release --locked
  if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }

  New-Item -ItemType Directory -Force -Path $dist | Out-Null
  Copy-Item $exe (Join-Path $dist $asset) -Force
  $hash = (Get-FileHash (Join-Path $dist $asset) -Algorithm SHA256).Hash.ToLowerInvariant()
  "$hash  $asset" | Set-Content -NoNewline -Encoding ascii (Join-Path $dist "$asset.sha256")

  Write-Host ""
  Write-Host "Created:"
  Write-Host "  dist\$asset"
  Write-Host "  dist\$asset.sha256"
  Write-Host ""
  Write-Host "This builds only Windows. For Linux and macOS, tag and push a release:"
  Write-Host "  release.bat v$Version"
}
finally {
  Pop-Location
}
