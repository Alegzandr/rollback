#!/bin/bash
# Runs the engine for real on a Windows machine, from the engine folder, and checks its clips.
# Usage: engine-test.sh desktop|game|cut|administrator
set -euo pipefail

github="$(cd "$(dirname "$0")" && pwd)"
data="$(cygpath "$LOCALAPPDATA")/Rollback"
videos="$(cygpath "$USERPROFILE")/Videos/Rollback"
log="$data/logs/engine.log"
engine=./package/Rollback.exe
game=target/x86_64-pc-windows-msvc/debug/examples/fullscreen_game.exe

script() { powershell -NoProfile -ExecutionPolicy Bypass -File "$(cygpath -w "$github/$1")" "${@:2}"; }
press_f8() { script key.ps1 0x77; }

# Waits until the log holds this many lines with this text.
wait_for() {
  for _ in $(seq "${3:-60}"); do
    if [ "$(grep -c "$1" "$log" 2> /dev/null)" -ge "$2" ]; then return; fi
    sleep 1
  done
  echo "Never logged: $1"
  grep -v "cargo_obs_build" "$log"
  exit 1
}

newest() { ls -t "$videos"/*"$1".mp4 | head -n 1; }

frames() {
  ffprobe -v error -select_streams v -count_packets -show_entries stream=nb_read_packets -of csv=p=0 "$1" | tr -dc 0-9
}

# check FILE SIZE RATE: the format, both sound tracks, and a picture that reaches the top edge.
check() {
  # FFmpeg does not find accents under the Unix form of a path.
  cp "$1" checked.mp4
  echo "== $1, $(frames checked.mp4) frames"
  set -- checked.mp4 "$2" "$3"
  ffprobe -v error -show_entries stream=codec_name,width,height,duration -of default=nw=1 "$1"
  test "$(ffprobe -v error -select_streams v -show_entries stream=width,height -of csv=p=0:s=x "$1" | tr -d '\r')" = "$2"
  test "$(ffprobe -v error -select_streams v -show_entries stream=avg_frame_rate -of csv=p=0 "$1" | tr -d '\r')" = "$3"
  # The runner has no sound card: both tracks must be there anyway.
  test "$(ffprobe -v error -select_streams a -show_entries stream=index -of csv=p=0 "$1" | wc -l)" -eq 2
  # 16 is black.
  brightness=$(ffmpeg -v error -sseof -1 -i "$1" -frames:v 1 \
    -vf crop=iw:16:0:0,signalstats,metadata=print:key=lavfi.signalstats.YAVG:file=- -f null - |
    sed -n 's/.*YAVG=\([0-9]*\).*/\1/p' | tail -n 1)
  echo "brightness at the top: $brightness"
  test "$brightness" -gt 30
}

settings() { printf '%s\n' "$@" > "$data/config.toml"; }

# What a failed test may have left.
for left in Rollback powershell fullscreen_game; do taskkill //f //im $left.exe &> /dev/null || true; done
rm -f "$log"
mkdir -p "$videos"
case "$1" in
  desktop)
    script moving-window.ps1 &
    script key.ps1 -TakeF8 45 &
    sleep 5
    $engine --run-for 75 --watch-picture < /dev/null &
    running=$!
    # F8 is taken at first, which must be reported, then comes back.
    wait_for "the shortcut does not work" 1 120
    wait_for "Press F8 to save a clip" 1
    sleep 5
    press_f8
    wait_for "Saved" 1
    desktop=$(grep -o "desktop at [0-9x]*" "$log" | head -n 1 | cut -d ' ' -f 3)
    check "$(newest "")" "$desktop" 60/1

    settings 'shortcut = "Ctrl+Shift+F9"' 'clip_seconds = 15' 'resolution = 480' 'fps = 30' "folder = 'C:\\Rollback clips'"
    wait_for "Press Ctrl+Shift+F9" 1
    wait_for "starting a new buffer" 1
    sleep 4
    script key.ps1 0x11 0x10 0x78
    wait_for "Saved" 2
    check "$(ls "/c/Rollback clips"/*.mp4)" "$((${desktop%x*} * 480 / ${desktop#*x} / 4 * 4))x480" 30/1

    # An unplugged drive: the clip goes to the default folder.
    settings 'clip_seconds = 15' "folder = 'Q:\\Clips'"
    powershell -NoProfile -Command "Set-DisplayResolution -Width 1280 -Height 720 -Force" || true
    wait_for "starting a new buffer" 2
    sleep 5
    grep "desktop at" "$log" | tail -n 1
    press_f8
    wait_for "Saved" 3
    grep "instead of the chosen folder" "$log"
    check "$(newest "")" "$(grep -o "desktop at [0-9x]*" "$log" | tail -n 1 | cut -d ' ' -f 3)" 60/1
    powershell -NoProfile -Command "Set-DisplayResolution -Width ${desktop%x*} -Height ${desktop#*x} -Force" || true
    wait "$running"
    if grep -E "black picture|frozen picture|no frame" "$log"; then exit 1; fi
    # Close the moving window, which would stay on top.
    taskkill //f //im powershell.exe > /dev/null
    ;;

  # A game cannot take the screen away from this machine, so the detection is told it did.
  game)
    settings 'clip_seconds = 15'
    # Accents and an apostrophe must survive, in the window's name and in the file's.
    cp "$game" "./Jeu d'été.exe"
    $engine --run-for 40 --assume-exclusive < /dev/null &
    running=$!
    wait_for "Press F8" 1
    "./Jeu d'été.exe" 25 1280 720 &
    wait_for "Game capture works in Jeu d'été.exe" 1
    sleep 4
    press_f8
    wait_for "Saved" 1
    wait "$running"
    grep -iE "error|warning|game-capture|hook" "$data/logs/obs.log" || true
    grep "The screen shows 1280x720" "$log"
    # The game changed the resolution, not the desktop: same buffer, same size, no black bars.
    if grep "starting a new buffer" "$log"; then exit 1; fi
    check "$(newest "Jeu d'été")" "$(grep -o "desktop at [0-9x]*" "$log" | head -n 1 | cut -d ' ' -f 3)" 60/1
    ;;

  cut)
    settings 'clip_seconds = 60'
    script moving-window.ps1 -Noise &
    sleep 5
    $engine --run-for 70 < /dev/null &
    running=$!
    wait_for "Press F8" 1
    sleep 35
    script cut-save.ps1 "$(cygpath -w "$videos")"
    cut=$(newest "")
    wait_for "Clip not saved" 1
    echo "Frames left in the cut clip: $(frames "$cut")"
    ffmpeg -v error -i "$cut" -f null -
    test "$(frames "$cut")" -gt 60
    # OBS stops the buffer when a write fails. It starts again, without the old pictures.
    wait_for "starting it again" 1
    sleep 6
    press_f8
    wait_for "Saved" 1
    errors=$(ffmpeg -v error -i "$(newest "")" -f null - 2>&1)
    echo "$(frames "$(newest "")") frames in the next clip. $errors"
    test -z "$errors"
    test "$(frames "$(newest "")")" -lt 900
    wait "$running"
    taskkill //f //im powershell.exe > /dev/null
    # Too big to keep.
    rm -f "$cut" "$(newest "")"
    ;;

  administrator)
    settings 'clip_seconds = 15'
    # This runner is an administrator. The engine starts with the rights of a normal user.
    # Windows calls these levels S-1-16-8192 and S-1-16-12288.
    printf '@C:\\Windows\\System32\\whoami.exe /groups > "%%LOCALAPPDATA%%\\Rollback\\level.txt" 2>&1\r\n' > level.cmd
    script normal-user.ps1 "cmd.exe /c $(cygpath -w "$PWD/level.cmd")"
    sleep 5
    grep "Mandatory Level" "$data/level.txt"
    grep -q "S-1-16-8192" "$data/level.txt"
    /c/Windows/System32/whoami.exe //groups | grep "S-1-16-12288"
    script normal-user.ps1 "$(cygpath -w "$PWD/package/Rollback.exe") --run-for 60"
    sleep 1
    wait_for "Press F8" 1
    sleep 3
    # First with only programs of a normal user, to tell the shortcut from the test's own keys.
    press_f8
    sleep 3
    echo "Nothing in front: $(grep "Saved" "$log" || echo "not saved")"
    script normal-user.ps1 "$(cygpath -w "$PWD/$game") 12"
    sleep 5
    press_f8
    sleep 3
    echo "Normal game in front: $(grep "Saved .*fullscreen_game" "$log" || echo "not saved")"
    sleep 8
    "$game" 20 &
    sleep 6
    press_f8
    sleep 3
    echo "Administrator game in front: $(grep "Saved .*fullscreen_game" "$log" | sed -n 2p)"
    test "$(grep -c "Saved .*fullscreen_game" "$log")" -eq 2
    wait_for "Quitting" 1
    ;;
esac
