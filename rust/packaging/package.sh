#!/bin/sh
# Build a native archive. System GTK and FFmpeg are kept outside the package.
set -eu
cd "$(dirname "$0")/.."
case "$*" in
    "") variant=desktop ;;
    --cli) variant=cli; set -- --no-default-features ;;
    *) echo "Usage: $0 [--cli]" >&2; exit 2 ;;
esac
os=$(uname -s)
case "$os" in
    Linux|Darwin) ;;
    *) echo "Use package-windows.ps1 on Windows" >&2; exit 1 ;;
esac
cargo build --release --locked --workspace "$@"
version=$(awk -F '"' '/^version = /{print $2;exit}' Cargo.toml)
name="voicebrief-rs-$version-$os-$(uname -m)-$variant"
mkdir -p dist
stage=$(mktemp -d "dist/build.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
root="$stage/$name"
mkdir -p "$root/bin"
cp README.md VALIDATION.md ../LICENSE.txt "$root/"
cp "${CARGO_TARGET_DIR:-target}/release/voicebrief-rs" "$root/bin/"
if [ "$variant" = desktop ]; then
    case "$os" in
        Linux)
            mkdir -p "$root/share/applications"
            cp packaging/org.soyrochus.VoiceBriefRust.desktop "$root/share/applications/"
            ;;
        Darwin)
            bundle="$root/VoiceBrief Rust.app/Contents"
            mkdir -p "$bundle/MacOS"
            cp packaging/Info.plist "$bundle/"
            cp packaging/VoiceBriefRust "$bundle/MacOS/"
            ln "$root/bin/voicebrief-rs" "$bundle/MacOS/voicebrief-rs"
            ;;
    esac
fi
tar -czf "$stage/$name.tar.gz" -C "$stage" "$name"
mv "$stage/$name.tar.gz" dist/
printf '%s\n' "dist/$name.tar.gz"
