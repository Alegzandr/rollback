#!/bin/bash
# On Windows, fetches the FFmpeg that makes the previews, cuts and exports the clips:
#   packaging/ffmpeg.sh OUT
# Puts ffmpeg.exe in OUT, with its licence and the address of its source.
set -euo pipefail

out="$1"
version=8.1.1
sum=6f58ce889f59c311410f7d2b18895b33c03456463486f3b1ebc93d97a0f54541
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
