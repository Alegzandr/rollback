#!/bin/bash
# Installs Rollback for real, lets it update itself, uses it and removes it. Only on a
# disposable Windows machine, from the engine folder:
#   ../packaging/update-test.sh CURRENT NEXT [published]
# CURRENT and NEXT are two outputs of pack.sh, NEXT being made from CURRENT. Once NEXT is
# published, the update comes from GitHub, and only the installer and the feeds are needed.
set -euo pipefail

github="$(cd "$(dirname "$0")/../.github" && pwd)"
current="$1" next="$2" published="${3:-}"
root="$(cygpath "$LOCALAPPDATA")/RollbackApp"
data="$(cygpath "$LOCALAPPDATA")/Rollback"
log="$data/logs/engine.log"
startup='HKCU\Software\Microsoft\Windows\CurrentVersion\Run'
startup_choices='HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run'
game=target/x86_64-pc-windows-msvc/debug/examples/fullscreen_game.exe

version_of() { jq -r '.Assets[] | select(.Type == "Full") | .Version' "$1/releases.win-x64.json" | tr -d '\r'; }
from="$(version_of "$current")" to="$(version_of "$next")"

fail() {
  echo "::error::$1"
  for file in "$log" served.log "$(cygpath "$LOCALAPPDATA")"/velopack/*.log "$root"/*.log; do
    if [ -f "$file" ]; then echo "== $file"; tail -n 60 "$file"; fi
  done
  exit 1
}
ok() { echo "ok: $1"; }
# wait_for TEXT SECONDS
wait_for() {
  for _ in $(seq "$2"); do
    if grep -qF "$1" "$log" 2> /dev/null; then return; fi
    sleep 1
  done
  fail "never logged: $1"
}
logged() { grep -qF "$1" "$log"; }
script() { powershell -NoProfile -ExecutionPolicy Bypass -File "$(cygpath -w "$github/$1")" "${@:2}"; }

programs() { tasklist //fo csv //nh | tr -d '\r' | cut -d '"' -f 2 | grep -iE '^(Rollback|Rollback-UI|ffmpeg)\.exe$' | sort -u; }
# everything_ends AFTER
everything_ends() {
  for _ in $(seq 20); do
    if [ -z "$(programs)" ]; then
      ok "nothing runs after $1"
      return
    fi
    sleep 0.5
  done
  fail "after $1, still running: $(programs | xargs)"
}
open_window() {
  "$root/current/Rollback.exe" &> /dev/null &
  wait_for "The interface is connected" 60
  sleep 3
}
start_both() {
  rm -f "$log"
  "$root/current/Rollback.exe" --background &> /dev/null &
  wait_for "Press F8" 60
  open_window
}
exports="$(cygpath "$USERPROFILE")/Videos/Rollback/Exports"
start_export() {
  python "$(cygpath -w "$github/start-export.py")"
  for _ in $(seq 120); do
    if ls "$exports"/.rollback-export-* &> /dev/null; then return; fi
    sleep 0.25
  done
  fail "the export does not start"
}
no_export() { if ls "$exports"/*.mp4 &> /dev/null; then fail "the export ended too early, or was cut short"; fi; }

taskkill //f //im Rollback.exe &> /dev/null || true
mkdir -p "$data"
printf 'clip_seconds = 20\n' > "$data/config.toml"

"$current/Rollback-Setup.exe" --silent
test -f "$root/current/Rollback.exe" || fail "nothing installed"
MSYS_NO_PATHCONV=1 reg query "$startup" /v Rollback | grep -F -- '--background' || fail "does not start with Windows"
test -f "$(cygpath "$APPDATA")/Microsoft/Windows/Start Menu/Programs/Rollback.lnk" || fail "not in the Start menu"
ok "$from is installed"
# As the task manager does. The update must leave it off.
off=030000000000000000000000
MSYS_NO_PATHCONV=1 reg add "$startup_choices" /v Rollback /t REG_BINARY /d "$off" /f > /dev/null

if [ -n "$published" ]; then
  rm -f "$log"
  "$root/current/Rollback.exe" --background &> /dev/null &
else
  python -u -m http.server 8123 --bind 127.0.0.1 --directory "$(cygpath -w "$next")" &> served.log &
  server=$!
  trap 'kill $server 2> /dev/null || true' EXIT
  "$game" 45 &
  playing=$!
  sleep 3
  rm -f "$log"
  "$root/current/Rollback.exe" --background --updates-from http://127.0.0.1:8123/ &> /dev/null &
  wait_for "Version $to is available" 60
  sleep 15
  kill -0 "$playing" 2> /dev/null || fail "the game stopped too early to prove anything"
  if logged "Updating to" || logged "downloaded in"; then fail "updated during a game"; fi
  ok "nothing happens during a game"
fi

# The new version starts a new log.
wait_for "Installed as version $to" 120
wait_for "Press F8" 60
logged "OBS already present" || fail "OBS was not in the package"
# From the website, as on a real PC.
wait_for "List of excluded games" 30
grep -F "List of excluded games" "$log"
if [ -z "$published" ]; then
  grep -F 'GET /' served.log
  grep -q -- '-delta.nupkg' served.log || fail "the difference was not used"
  if grep -q -- '-full.nupkg' served.log; then fail "the whole package was downloaded"; fi
fi
MSYS_NO_PATHCONV=1 reg query "$startup_choices" /v Rollback | grep -qF "$off" || fail "the update turned the startup on"
ok "$from became $to by itself"

# Long enough for its export to last.
sleep 18
script key.ps1 0x77
wait_for "Saved" 30
ok "it saves clips"

# "Quit" in the menu of the icon does the same.
open_window
start_export
script window-message.ps1 0x10
everything_ends "quitting during an export"
no_export
if ls "$exports"/.rollback-* &> /dev/null; then fail "a part of the export is left"; fi

start_both
start_export
taskkill //f //im Rollback.exe > /dev/null
everything_ends "the task manager ended it during an export"
no_export

start_both
script end-process.ps1 Rollback
sleep 5
test "$(programs)" = Rollback-UI.exe || fail "the window did not stay to offer a new start: $(programs | xargs)"
ok "the window stays after a crash"
# It finds the next engine, and goes with it at the end of the session.
rm -f "$log"
"$root/current/Rollback.exe" --background &> /dev/null &
wait_for "The interface is connected" 60
wait_for "Press F8" 60
script window-message.ps1 0x16 1
everything_ends "the end of the session"

# As from the settings of Windows, while it runs.
start_both
"$root/Update.exe" --uninstall --silent
everything_ends "the uninstallation"
test ! -e "$root/current" || fail "the program is still there"
if MSYS_NO_PATHCONV=1 reg query "$startup" /v Rollback &> /dev/null; then fail "still starts with Windows"; fi
if MSYS_NO_PATHCONV=1 reg query "$startup_choices" /v Rollback &> /dev/null; then fail "the startup choice is still there"; fi
test -f "$data/config.toml" || fail "the settings are gone"
ok "removed, without the settings and the clips"
