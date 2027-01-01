#!/bin/bash
# On Windows, fetches the FFmpeg that makes the previews, cuts and exports the clips:
#   packaging/ffmpeg.sh OUT
# Puts ffmpeg.exe in OUT, with its licence and the address of its source.
set -euo pipefail

out="$1"
version=8.1.2
sum=db580001caa24ac104c8cb856cd113a87b0a443f7bdf47d8c12b1d740584a2ec
name="ffmpeg-$version-essentials_build"

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
curl -fsSL --retry 3 -o "$work/ffmpeg.zip" "https://github.com/GyanD/codexffmpeg/releases/download/$version/$name.zip"
echo "$sum  $work/ffmpeg.zip" | sha256sum -c > /dev/null
# The tar of Windows reads zip files, and the one of Git does not.
(cd "$work" && "$(cygpath "$SYSTEMROOT")/System32/tar.exe" -xf ffmpeg.zip)
mkdir -p "$out/licenses"
cp "$work/$name/bin/ffmpeg.exe" "$out/"
cp "$work/$name/LICENSE" "$out/licenses/FFMPEG-LICENSE.txt"
cp "$work/$name/README.txt" "$out/licenses/FFMPEG-README.txt"
echo "ffmpeg $version is in $out"
