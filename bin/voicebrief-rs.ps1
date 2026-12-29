# Launch VoiceBrief Rust without changing the caller's working directory.
$rustDir = Join-Path (Split-Path -Parent $PSScriptRoot) 'rust'
$targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $rustDir 'target' }
$onWindows = $env:OS -eq 'Windows_NT'
$name = if ($onWindows) { 'voicebrief-rs.exe' } else { 'voicebrief-rs' }

foreach ($profile in 'release', 'debug') {
    $binary = Join-Path (Join-Path $targetDir $profile) $name
    if (Test-Path -LiteralPath $binary -PathType Leaf) {
        & $binary @args
        exit $LASTEXITCODE
    }
}

if (-not (Get-Command cargo -CommandType Application -ErrorAction SilentlyContinue)) {
    Write-Error 'VoiceBrief Rust is not built. Install Cargo or build voicebrief-rs first.'
    exit 1
}

$manifest = Join-Path $rustDir 'Cargo.toml'
$features = @()
if ($onWindows) {
    $features += '--no-default-features'
}
& cargo run --quiet --locked --release --manifest-path $manifest @features '--' @args
exit $LASTEXITCODE
