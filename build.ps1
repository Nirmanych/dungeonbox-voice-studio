$ErrorActionPreference = "Stop"
$env:RUSTFLAGS = "-C target-feature=+crt-static"

Set-Location $PSScriptRoot

Write-Host "Building RTVoiceTTSWrapper (release, +crt-static)..."
cargo build --release -p rtvoice-tts-wrapper
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "Building DungeonBoxVoiceStudio (release, +crt-static)..."
cargo build --release -p dungeonbox-voice-studio
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$wrapperExe = Join-Path $PSScriptRoot "target\release\RTVoiceTTSWrapper.exe"
$guiExe = Join-Path $PSScriptRoot "target\release\DungeonBoxVoiceStudio.exe"

$wSize = (Get-Item $wrapperExe).Length / 1KB
$gSize = (Get-Item $guiExe).Length / 1KB
$wHash = (Get-FileHash $wrapperExe -Algorithm SHA256).Hash
$gHash = (Get-FileHash $guiExe -Algorithm SHA256).Hash

Write-Host ("RTVoiceTTSWrapper.exe     : {0:N2} KB | SHA256: {1}" -f $wSize, $wHash)
Write-Host ("DungeonBoxVoiceStudio.exe : {0:N2} KB | SHA256: {1}" -f $gSize, $gHash)
