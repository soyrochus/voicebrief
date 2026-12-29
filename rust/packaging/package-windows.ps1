$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot '..')
try {
    cargo build --release --locked --workspace --no-default-features
    if ($LASTEXITCODE -ne 0) { throw 'Cargo build failed' }
    $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
    $version = (Select-String -Path Cargo.toml -Pattern '^version = "([^"]+)"').Matches[0].Groups[1].Value
    $arch = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture
    New-Item -ItemType Directory -Force -Path dist | Out-Null
    $archive = "dist/voicebrief-rs-$version-Windows-$arch-cli.zip"
    Compress-Archive -LiteralPath "$target/release/voicebrief-rs.exe",'README.md','VALIDATION.md','../LICENSE.txt' -DestinationPath $archive -Force
    Write-Output $archive
} finally {
    Pop-Location
}
