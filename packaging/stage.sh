#!/bin/bash
# Lays out the folder that Rollback is installed as: the engine, the parts of OBS it uses,
# FFmpeg, the interface and the licences. On Windows, once the engine is built:
#   packaging/stage.sh OUT ENGINE [INTERFACE]
# ENGINE is Rollback.exe, and INTERFACE the folder of Rollback-UI.exe.
set -euo pipefail

packaging="$(cd "$(dirname "$0")" && pwd)"
out="$1" engine="$2" interface="${3:-}"

obs="$(mktemp -d)"
trap 'rm -rf "$obs"' EXIT
rm -rf "$out"
mkdir -p "$out/obs-plugins/64bit" "$out/data/obs-plugins" "$out/licenses"
cp "$engine" "$out/Rollback.exe"

# The engine itself fetches the exact version of OBS it was built for, and checks it.
cp "$engine" "$obs/"
"$obs/Rollback.exe" --install-obs

powershell -NoProfile -ExecutionPolicy Bypass -File "$(cygpath -w "$packaging/check-obs.ps1")" "$(cygpath -w "$obs")"

# A third of what it fetched. Every library here is needed by another one, down to the plugins.
cp "$obs"/{obs,libobs-d3d11,libobs-winrt,w32-pthreads,zlib,libcurl,librist,srt,libx264-164}.dll "$out/"
cp "$obs"/{avcodec-61,avdevice-61,avfilter-10,avformat-61,avutil-59,swresample-5,swscale-8}.dll "$out/"
# Writes the clips, then says what the graphics card can encode.
cp "$obs"/{obs-ffmpeg-mux,obs-amf-test,obs-nvenc-test,obs-qsv-test}.exe "$out/"
cp -r "$obs/data/libobs" "$out/data/"
for plugin in obs-ffmpeg obs-nvenc obs-qsv11 obs-x264 win-capture win-wasapi; do
  cp "$obs/obs-plugins/64bit/$plugin.dll" "$out/obs-plugins/64bit/"
  cp -r "$obs/data/obs-plugins/$plugin" "$out/data/obs-plugins/"
  # Names of settings that nobody sees.
  find "$out/data/obs-plugins/$plugin/locale" -type f ! -name en-US.ini -delete
done

# OBS needs the Visual C++ runtime, which is not part of Windows.
vswhere="$(cygpath "$PROGRAMFILES (x86)")/Microsoft Visual Studio/Installer/vswhere.exe"
visual_studio="$(cygpath "$("$vswhere" -latest -products '*' -property installationPath | tr -d '\r')")"
runtime="$(ls -d "$visual_studio"/VC/Redist/MSVC/*/x64/Microsoft.VC*.CRT | sort -V | tail -n 1)"
cp "$runtime"/{msvcp140,vcruntime140,vcruntime140_1}.dll "$out/"

# Makes the previews and cuts the clips.
"$packaging/ffmpeg.sh" "$out"

if [ -n "$interface" ]; then
  test -f "$interface/Rollback-UI.exe"
  cp -r "$interface" "$out/ui"
fi

cp "$packaging/../LICENSE" "$out/licenses/LICENSE.txt"
cp "$packaging"/{OBS,VISUAL-C}-NOTICE.txt "$out/licenses/"
(cd "$packaging/../engine" &&
  cargo about generate --locked -c ../packaging/about.toml ../packaging/about.hbs) > "$out/licenses/RUST-LICENSES.txt"

du -sh "$out"
