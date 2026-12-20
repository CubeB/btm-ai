#!/bin/sh
# Builds ai_plus.wasm: the crate, linked at the mod window of core/src/play/aimod.rs (base 65536, a table of its own),
# then the canonical-NaN pass, the fuel pass and the NaN check. FUEL_PASS and NAN_PASS name a wasm_fuel.py and a wasm_nan.py;
# the repository's own are the defaults.
set -e
cd "$(dirname "$0")"
FUEL_PASS=${FUEL_PASS:-$PWD/../tools/wasm_fuel.py}
NAN_PASS=${NAN_PASS:-$PWD/../tools/wasm_nan.py}
export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-1.99.1}
export PATH="$HOME/.local/share/btm-playtest-tools/bin:$PATH"
LINKER=$PWD/ld-wrap.sh
# Windows (Git Bash or MSYS2): rustc there cannot run a shell script as the linker, so a .cmd beside it runs it.
case "$(uname -s)" in MINGW*|MSYS*)
  printf '@sh "%%~dp0ld-wrap.sh" %%*\r\n' > .ld-wrap.cmd
  trap 'rm -f .ld-wrap.cmd' EXIT
  LINKER=$PWD/.ld-wrap.cmd ;;
esac
cargo rustc --release --target wasm32-unknown-unknown -- -C linker="$LINKER" -C target-cpu=mvp -C target-feature=+sign-ext,+bulk-memory,-nontrapping-fptoint,-multivalue,-reference-types \
 -C link-arg=--import-memory -C link-arg=--import-table -C link-arg=--global-base=65536 -C link-arg=--table-base=1 \
 -C link-arg=--no-entry -C link-arg=-zstack-size=16384 -C link-arg=--gc-sections
python3 -I "$NAN_PASS" target/wasm32-unknown-unknown/release/ai_plus.wasm -o target/nan.wasm
python3 -I "$FUEL_PASS" target/nan.wasm -o ai_plus.wasm
python3 -I "$NAN_PASS" ai_plus.wasm --check
ls -l ai_plus.wasm
