#!/bin/bash
# Makes the files of a release from the folder that stage.sh laid out:
#   packaging/pack.sh STAGE VERSION OUT [PREVIOUS]
# PREVIOUS is the full package of the release before, which installed copies are updated from.
# OUT then holds the installer, the packages and the feed, and nothing else.
set -euo pipefail

packaging="$(cd "$(dirname "$0")" && pwd)"
stage="$1" version="$2" out="$3" previous="${4:-}"
id=RollbackApp channel=win-x64

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
from=
if [ -n "$previous" ]; then
  from="$(basename "$previous")"
  from="${from#"$id-"}"
  from="${from%"-$channel-full.nupkg"}"
  cp "$previous" "$work/"
fi

# The identifier names the folder in %LOCALAPPDATA%, which must not be the one of the data:
# removing Rollback deletes it.
vpk pack --packId "$id" --packVersion "$version" --packTitle Rollback --packAuthors Rollback \
  --packDir "$(cygpath -w "$stage")" --mainExe Rollback.exe --icon "$(cygpath -w "$packaging/../brand/logo/rollback.ico")" \
  --runtime "$channel" --channel "$channel" --shortcuts StartMenuRoot --outputDir "$(cygpath -w "$work")"

rm -rf "$out"
mkdir -p "$out"
mv "$work/$id-$channel-Setup.exe" "$out/Rollback-Setup.exe"
mv "$work/$id-$version-$channel"-*.nupkg "$out/"
# Only this version, and what the difference starts from: Velopack does not check it, so the
# engine does.
jq --arg version "$version" --arg from "$from" \
  '{DeltaFrom: (if $from == "" then null else $from end), Assets: [.Assets[] | select(.Version == $version)]}' \
  "$work/releases.$channel.json" > "$out/releases.$channel.json"
jq -e --arg from "$from" '[.Assets[].Type] | sort == (if $from == "" then ["Full"] else ["Delta", "Full"] end)' \
  "$out/releases.$channel.json" > /dev/null
ls -l "$out"
