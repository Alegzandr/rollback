#!/bin/sh
# Runs clippy for Windows from another system: `./check.sh --all-targets -- -D warnings`.
# aws-lc-sys, which velopack brings, compiles C, and there is no Windows compiler here. Clippy
# links nothing, so an empty library is enough. Never build a program with this.
set -eu
cd "$(dirname "$0")"
# Always the same path: another one would build aws-lc-sys again.
tools=$PWD/target/no-compiler
mkdir -p "$tools"
cat > "$tools/cc" <<'CC'
#!/bin/sh
# Creates the file that the compiler or the archiver was asked for.
for arg; do
  if [ "${previous:-}" = -o ]; then : > "$arg"; fi
  case "$arg" in
    [-/][Oo][Uu][Tt]:*) : > "${arg#*:}" ;;
    [-/]Fo*) : > "${arg#???}" ;;
    *.a | *.lib) : > "$arg" ;;
  esac
  previous=$arg
done
CC
chmod +x "$tools/cc"
export CC_x86_64_pc_windows_msvc="$tools/cc" AR_x86_64_pc_windows_msvc="$tools/cc"
cargo clippy "$@"
