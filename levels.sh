#!/bin/sh
# Builds each level of levels.txt as ai_plus_NAME.wasm, beside ai_plus.wasm (which is left as the build with no knob set).
set -e
cd "$(dirname "$0")"
grep -v '^#' levels.txt | while read -r name knobs; do
  [ -n "$name" ] || continue
  env $(for k in $knobs; do printf 'KNOB_%s ' "$k"; done) sh build.sh > /dev/null
  cp ai_plus.wasm "ai_plus_$name.wasm"
  echo "ai_plus_$name.wasm: ${knobs:-no knob set}"
done
sh build.sh > /dev/null
