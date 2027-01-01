#!/bin/bash
# One step for macOS: checks what is needed, builds Nilku and opens it.
# Everything it prints is also saved to dist/mac-build.log.
set -uo pipefail
cd "$(dirname "$0")/.."
mkdir -p dist
log=dist/mac-build.log

run() {
  set -euo pipefail
  echo "macOS $(sw_vers -productVersion), $(uname -m)"
  if ! xcode-select -p >/dev/null 2>&1; then
    xcode-select --install || true
    echo "Apple's developer tools are missing. Finish the installer that just opened, then run this again."
    return 1
  fi
  [ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
  if command -v rustup >/dev/null; then
    rustup update stable --no-self-update
    export RUSTUP_TOOLCHAIN=stable
  elif ! command -v cargo >/dev/null; then
    echo "Installing Rust from rustup.rs"
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
    . "$HOME/.cargo/env"
  fi
  cargo --version
  cargo test --locked
  bash scripts/bundle-macos.sh
}

(run) 2>&1 | tee "$log"
status=${PIPESTATUS[0]}
if [ "$status" -ne 0 ]; then
  echo "BUILD FAILED" | tee -a "$log"
  exit "$status"
fi
echo "BUILD OK" | tee -a "$log"
# Quit an older copy so the new one is the one that opens.
pkill -x nilku 2>/dev/null && sleep 1
open --stdout "$PWD/dist/nilku-run.log" --stderr "$PWD/dist/nilku-run.log" dist/Nilku.app
