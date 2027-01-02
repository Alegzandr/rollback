#!/bin/bash
# Runs the engine for real on a Windows machine, from the engine folder, and checks its clips.
# Usage: engine-test.sh disk|desktop|game|still|av1|hdr|session|cut|sound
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

# The screen of the runner is not always at 60 Hz.
rate() { grep -o "at [0-9.]* frames per second" "$log" | tail -n 1 | cut -d ' ' -f 2; }

settings() { printf '%s\n' "$@" > "$data/config.toml"; }

# What a failed test may have left.
for left in Rollback powershell fullscreen_game ffplay; do taskkill //f //im $left.exe &> /dev/null || true; done
rm -f "$log"
mkdir -p "$videos" "$data"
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
    check "$(newest "")" "$desktop" "$(rate)/1"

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
    check "$(newest "")" "$(grep -o "desktop at [0-9x]*" "$log" | tail -n 1 | cut -d ' ' -f 3)" "$(rate)/1"
    powershell -NoProfile -Command "Set-DisplayResolution -Width ${desktop%x*} -Height ${desktop#*x} -Force" || true
    wait "$running"
    if grep -E "black picture|frozen picture|no frame|does not start|buffer stopped" "$log"; then exit 1; fi
    # Close the moving window, which would stay on top.
    taskkill //f //im powershell.exe > /dev/null
    ;;

  # A game cannot take the screen away from this machine, so the detection is told it did.
  game)
    settings 'clip_seconds = 15'
    # Accents and an apostrophe must survive, in the window's name and in the file's.
    cp "$game" "./Jeu d'été.exe"
    cp "$game" ./Refuses.exe
    cp "$game" ./Hides.exe
    cp "$game" ./Listed.exe
    mkdir -p website
    echo "listed.exe # Added after this version" > website/no-game-capture.txt
    python -u -m http.server 8124 --bind 127.0.0.1 --directory website &> /dev/null &
    website=$!
    # The engine asks once, as soon as it starts.
    curl -fsS --retry 30 --retry-delay 1 --retry-connrefused -o /dev/null http://127.0.0.1:8124/no-game-capture.txt
    $engine --run-for 135 --assume-exclusive --exclusions-from http://127.0.0.1:8124/no-game-capture.txt < /dev/null &
    running=$!
    wait_for "Press F8" 1
    wait_for "1 published" 1
    kill "$website"
    ./Listed.exe 10
    grep "Listed.exe is in exclusive fullscreen and refuses game capture" "$log"
    # Asked once, then left alone although it goes on.
    REFUSE_HOOKS=1 ./Refuses.exe 20
    grep "Refuses.exe" "$log"
    grep "Game capture gets nothing from Refuses.exe" "$log"
    test "$(grep -ci "attempting to hook process: Refuses.exe" "$data/logs/obs.log")" = 1
    # Its clips would show the desktop: the user is told, and it is not entered either.
    HIDE=1 ./Hides.exe 14 &
    hiding=$!
    wait_for "Hides.exe hides from captures" 1
    sleep 7
    press_f8
    wait_for "The clip does not show" 1
    wait "$hiding"
    if grep -iE "attempting to hook process: (Hides|Listed).exe" "$data/logs/obs.log"; then exit 1; fi
    "./Jeu d'été.exe" 25 1280 720 &
    wait_for "Game capture works in Jeu d'été.exe" 1
    sleep 4
    press_f8
    wait_for "Saved" 2
    # The screen is not asked for while the game capture stands in for it, then comes back.
    wait_for "Screen capture at rest" 1
    wait_for "Screen capture back" 1
    script moving-window.ps1 &
    sleep 20
    press_f8
    wait_for "Saved" 3
    after=$(newest "")
    wait "$running"
    taskkill //f //im powershell.exe > /dev/null
    grep -iE "error|warning|game-capture|hook" "$data/logs/obs.log" || true
    grep "The screen shows 1280x720" "$log"
    # The game changed the resolution, not the desktop: same buffer, same size, no black bars.
    if grep "starting a new buffer" "$log"; then exit 1; fi
    check "$(newest "Jeu d'été")" "$(grep -o "desktop at [0-9x]*" "$log" | head -n 1 | cut -d ' ' -f 3)" "$(rate)/1"
    check "$after" "$(grep -o "desktop at [0-9x]*" "$log" | head -n 1 | cut -d ' ' -f 3)" "$(rate)/1"
    ;;

  # A game that stands still is no proof against the screen capture, which must not be replaced.
  still)
    settings 'clip_seconds = 15'
    $engine --run-for 50 --doubt-screen < /dev/null &
    running=$!
    wait_for "Press F8" 1
    STILL=1 "$game" 16 &
    wait_for "The picture stands still, checking the screen capture" 1
    wait_for "Nothing wrong with the screen capture" 1 5
    press_f8
    wait_for "Saved" 1
    frames "$(newest "")"
    wait "$running"
    if grep -E "stuck on one picture|adding the game capture|starting a new buffer" "$log"; then exit 1; fi
    ;;

  # Needs virtual-sound-card.ps1. The last of the first clips holds the sounds that confirmed the others.
  sound)
    settings 'clip_seconds = 30' 'alert_volume = 100'
    ffplay -v error -nodisp -f lavfi "sine=frequency=440:sample_rate=48000" < /dev/null &
    game=$!
    $engine --run-for 120 < /dev/null &
    running=$!
    wait_for "Press F8" 1
    sleep 6
    for press in 1 2 3 4 5; do
      press_f8
      wait_for "Saved" $press
      sleep 3
    done
    if ! python "$github/check-sound.py" "$(newest "")"; then
      grep -E "Sound output|Microphone|PC sound" "$log"
      grep -i wasapi "$data/logs/obs.log"
      exit 1
    fi

    # The same for the sound that the settings play, once the others are out of the buffer.
    settings 'clip_seconds = 30' 'alert_volume = 0'
    sleep 32
    python "$github/preview-sound.py" 100 60 100
    sleep 3
    press_f8
    wait_for "Saved" 6
    python "$github/check-sound.py" "$(newest "")"

    # Another output, where nothing plays, and a microphone that is not there.
    other="$(grep "Sound output: CABLE In 16ch" "$log" | cut -d "'" -f 2)"
    settings 'clip_seconds = 30' "sound_device = '$other'" "microphone_device = '{0.0.1.00000000}.{gone}'"
    wait_for "PC sound: recording" 1
    wait_for "Microphone: the chosen device is gone" 1
    # The first press also reports what came before the change.
    sleep 1
    press_f8
    wait_for "Saved" 7
    sleep 3
    press_f8
    wait_for "Saved" 8
    wait_for "PC sound is silent" 1
    # And back.
    settings 'clip_seconds = 30'
    wait_for "PC sound: following Windows" 1
    wait "$running"
    kill "$game"
    if grep "starting a new buffer" "$log"; then exit 1; fi
    grep -E "Sound output|Microphone|PC sound" "$log"
    ;;

  # The runner has no GPU encoder, so a slow one stands in for it.
  av1)
    settings 'clip_seconds = 15' 'resolution = 480' 'fps = 30'
    script moving-window.ps1 &
    $engine --run-for 45 --codec av1 < /dev/null &
    running=$!
    wait_for "Press F8" 1
    sleep 25
    press_f8
    wait_for "Saved" 1
    clip=$(newest "")
    check "$clip" "$(ffprobe -v error -select_streams v -show_entries stream=width,height -of csv=p=0:s=x "$(cygpath -w "$clip")" | tr -d '\r')" 30/1
    test "$(ffprobe -v error -select_streams v -show_entries stream=codec_name -of csv=p=0 checked.mp4 | tr -d '\r')" = av1
    ffmpeg -v error -i checked.mp4 -f null -
    wait "$running"
    taskkill //f //im powershell.exe > /dev/null
    ;;

  # Same stand-in. The machine's white must come out at the 200 nits that --assume-hdr sets.
  hdr)
    settings 'clip_seconds = 15' 'resolution = 480' 'fps = 30'
    script moving-window.ps1 &
    $engine --run-for 30 --assume-hdr --codec av1 < /dev/null &
    running=$!
    wait_for "Press F8" 1
    sleep 10
    press_f8
    wait_for "Saved" 1
    cp "$(newest "")" checked.mp4
    colors=$(ffprobe -v error -select_streams v -of csv=p=0 \
      -show_entries stream=pix_fmt,color_range,color_space,color_transfer,color_primaries checked.mp4 | tr -d '\r')
    echo "$colors"
    test "$colors" = yuv420p10le,tv,bt2020nc,smpte2084,bt2020
    white=$(ffmpeg -v error -sseof -1 -i checked.mp4 -frames:v 1 \
      -vf signalstats,metadata=print:key=lavfi.signalstats.YMAX:file=- -f null - | sed -n 's/.*YMAX=\([0-9]*\).*/\1/p' | tail -n 1)
    # 200 nits is 0.579 in PQ, so 571 out of 1023.
    echo "Brightest point: $white"
    test "$white" -gt 545
    test "$white" -lt 600
    wait "$running"
    taskkill //f //im powershell.exe > /dev/null
    ;;

  # What Windows tells the engine: a locked session, sleep, a second launch, the end.
  session)
    settings 'clip_seconds = 15'
    script moving-window.ps1 -Noise &
    $engine --background < /dev/null &
    running=$!
    wait_for "Clips are in" 1
    script window-message.ps1 0x2B1 7
    wait_for "Paused: the session is locked" 1
    press_f8
    wait_for "Clip not saved: the buffer is still empty" 1
    script window-message.ps1 0x2B1 8
    wait_for "Clips are in" 2
    script window-message.ps1 0x218 4
    wait_for "Paused: the PC goes to sleep" 1
    script window-message.ps1 0x218 18
    wait_for "Clips are in" 3
    sleep 20
    press_f8
    wait_for "Saved" 1
    guess=$(sed -n 's/.*measured: true.*clip_bytes: \([0-9]*\).*/\1/p' "$log" | tail -n 1)
    size=$(stat -c %s "$(newest "")")
    echo "Estimate: $guess bytes, clip: $size bytes"
    test "$guess" -gt $((size * 8 / 10))
    test "$guess" -lt $((size * 12 / 10))
    check "$(newest "")" "$(grep -o "desktop at [0-9x]*" "$log" | head -n 1 | cut -d ' ' -f 3)" "$(rate)/1"
    # The second one hands over to the first, which shows the clips as there is no interface.
    $engine < /dev/null
    wait_for "Opening .*Rollback" 1
    script window-message.ps1 0x10
    wait "$running"
    tail -n 1 "$log"
    # Nothing may be left.
    if taskkill //f //im Rollback.exe &> /dev/null; then exit 1; fi
    taskkill //f //im powershell.exe > /dev/null
    rm -f "$(newest "")"
    ;;

  # The buffer on the disk gives the same clips, and leaves nothing behind.
  disk)
    waiting() { find "$data/buffer" -type f 2> /dev/null | wc -l; }
    settings 'clip_seconds = 15' 'buffer_on_disk = true'
    # What a power cut may leave.
    mkdir -p "$data/buffer"
    echo old > "$data/buffer/old"
    script moving-window.ps1 -Noise &
    $engine < /dev/null &
    running=$!
    wait_for "on the disk at most" 1
    wait_for "Clips are in" 1
    sleep 22
    test ! -e "$data/buffer/old"
    test "$(waiting)" -ge 1
    press_f8
    wait_for "Saved" 1
    sleep 2
    press_f8
    wait_for "Saved" 2
    desktop=$(grep -o "desktop at [0-9x]*" "$log" | head -n 1 | cut -d ' ' -f 3)
    for clip in "$videos"/*.mp4; do
      if [ "$clip" -nt "$data/config.toml" ]; then
        check "$clip" "$desktop" "$(rate)/1"
        # Whole, in order, and as long as asked.
        test -z "$(ffmpeg -v error -i checked.mp4 -f null - 2>&1)"
        seconds=$(ffprobe -v error -show_entries format=duration -of csv=p=0 checked.mp4 | cut -d . -f 1)
        test "$seconds" -ge 13
        test "$seconds" -le 17
        test "$(frames checked.mp4)" -ge $((seconds * $(rate) * 8 / 10))
      fi
    done

    settings 'clip_seconds = 15'
    wait_for "starting a new buffer" 1
    wait_for "Clips are in" 2
    sleep 3
    test "$(waiting)" -eq 0
    press_f8
    wait_for "Saved" 3

    # Ended by force: Windows deletes the files itself.
    settings 'clip_seconds = 15' 'buffer_on_disk = true'
    wait_for "starting a new buffer" 2
    wait_for "Clips are in" 3
    sleep 5
    test "$(waiting)" -ge 1
    taskkill //f //im Rollback.exe > /dev/null
    wait "$running" || true
    test "$(waiting)" -eq 0
    if grep "Keeping the buffer in memory" "$log"; then exit 1; fi
    taskkill //f //im powershell.exe > /dev/null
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
    # The engine only counts the new pictures.
    seconds=$(sed -n 's/.*Saved .*about \([0-9]*\) s.*/\1/p' "$log")
    test "$(frames "$(newest "")")" -lt $(((seconds + 2) * $(rate)))
    wait "$running"
    taskkill //f //im powershell.exe > /dev/null
    # Too big to keep.
    rm -f "$cut" "$(newest "")"
    ;;
esac
