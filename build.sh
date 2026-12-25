#!/bin/sh
# Builds the mod's module, mod/ai_plus.wasm: the crate, linked as a handler module (ld-wrap.sh), then btm's canonical-NaN
# pass, its fuel pass and the checks of both.
#
#   BTM=PATH sh build.sh [FOLDER]     BTM is a checkout of ozgb/btm, for its tools folder; FOLDER is mod with none named
#
# It needs a Rust toolchain with the target wasm32-unknown-unknown, wasm-ld and python3 (RUSTUP_TOOLCHAIN and PYTHON name
# others). KNOB_NAME=VALUE in the environment sets a number of src/ (src/knob.rs).
set -eu
cd "$(dirname "$0")"
: "${BTM:?set BTM to a checkout of ozgb/btm}"
PY=${PYTHON:-python3}
OUT=${1:-mod}
LINKER=$PWD/ld-wrap.sh
# Windows (Git Bash or MSYS2): rustc there cannot run a shell script as the linker, so a .cmd beside it runs it.
case "$(uname -s)" in MINGW*|MSYS*)
  printf '@sh "%%~dp0ld-wrap.sh" %%*\r\n' > .ld-wrap.cmd
  trap 'rm -f .ld-wrap.cmd' EXIT
  LINKER=$PWD/.ld-wrap.cmd ;;
esac
# A build with debug numbers imports `Log` as well.
LOG=
if [ "${KNOB_DEBUG:-0}" != 0 ] || [ "${KNOB_AUDIT:-0}" != 0 ]; then LOG="--features log"; fi
# shellcheck disable=SC2086
cargo rustc --release --locked --target wasm32-unknown-unknown $LOG -- -C linker="$LINKER" -C relocation-model=pic -C target-cpu=mvp \
  -C target-feature=+sign-ext,-bulk-memory,-nontrapping-fptoint,-multivalue,-reference-types
mkdir -p "$OUT"
"$PY" -I "$BTM/tools/wasm_nan.py" target/wasm32-unknown-unknown/release/ai_plus.wasm -o target/nan.wasm
"$PY" -I "$BTM/tools/wasm_fuel.py" target/nan.wasm -o "$OUT/ai_plus.wasm"
"$PY" -I "$BTM/tools/wasm_nan.py" "$OUT/ai_plus.wasm" --check
"$PY" -I "$BTM/tools/wasm_fuel.py" "$OUT/ai_plus.wasm" --check
"$PY" -I pack.py "$OUT"
