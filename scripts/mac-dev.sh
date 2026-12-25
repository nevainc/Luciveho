#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
cargo build --locked -p luciveho-device --features fake-source
export LUCIVEHO_FIXTURES="$PWD"
exec npm run tauri -- dev --features test-source
