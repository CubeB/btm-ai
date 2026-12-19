#!/bin/sh
# Plays the mod against the game's own computer player over several maps, seeds and seats, and prints each match and
# the totals. A match is scenarios/duel.txt with the map and the seeds changed.
#
#   sh ai_plus/arena.sh GAME_DIR [MOD.wasm]
#
# MAPS (separated by ';'), SEEDS and JOBS in the environment change the defaults. It needs core/target/release/core,
# built from the repository's root.
set -e
cd "$(dirname "$0")/.."
GAME=${1:?usage: arena.sh GAME_DIR [MOD.wasm]}
MOD=${2:-ai_plus/ai_plus.wasm}
MAPS=${MAPS:-Painted Desert;Red Hot Lava;Greenhaven}
SEEDS=${SEEDS:-1 2 3}
JOBS=${JOBS:-6}
CORE=core/target/release/core
OUT=$(mktemp -d)
trap 'rm -rf "$OUT"' EXIT
TAB="$(printf '\t')"

n=0
IFS=';'
for map in $MAPS; do
  IFS=' '
  for seed in $SEEDS; do
    for seat in 0 1; do
      n=$((n + 1))
      sed "s/^map .*/map $map/; s/^game_seed .*/game_seed $seed/; s/^crt_seed .*/crt_seed $seed/" ai_plus/scenarios/duel.txt > "$OUT/$n.txt"
      printf '%s\t%s\t%s\t%s\n' "$n" "$map" "$seed" "$seat" >> "$OUT/list"
    done
  done
  IFS=';'
done
IFS=' '

run() {
  CORE_NOPRES=1 "$CORE" play --game "$GAME" "$OUT/$1.txt" --out "$OUT/$1.out" --ai-mod "$MOD" --ai-mod-players "$2" --report 1000000 > "$OUT/$1.log" 2>&1 || true
}

# JOBS matches at a time.
running=0
while IFS="$TAB" read -r id map seed seat; do
  run "$id" "$seat" &
  running=$((running + 1))
  if [ "$running" -ge "$JOBS" ]; then
    wait
    running=0
  fi
done < "$OUT/list"
wait

# One line a match: the mod's and the other's units left and units lost, and how the match ended.
field() { printf '%s\n' "$1" | sed -n "s/.* $2 \([0-9]*\).*/\1/p"; }
printf '%-16s %4s %4s  %9s %9s  %9s %9s  %s\n' map seed seat 'mod left' 'ai left' 'mod lost' 'ai lost' end
while IFS="$TAB" read -r id map seed seat; do
  log="$OUT/$id.log"
  mod=$(grep ' mod units ' "$log" | tail -1)
  ai=$(grep ' ai units ' "$log" | tail -1)
  end=$(grep '^testmode:' "$log" | tail -1 | sed 's/^testmode: //')
  ml=$(field "$mod" units); al=$(field "$ai" units); mx=$(field "$mod" losses); ax=$(field "$ai" losses)
  printf '%-16s %4s %4s  %9s %9s  %9s %9s  %s\n' "$map" "$seed" "$seat" "$ml" "$al" "$mx" "$ax" "${end:-failed}"
  printf '%s\t%s\t%s\t%s\t%s\n' "${ml:-0}" "${al:-0}" "${mx:-0}" "${ax:-0}" "${end:-failed}" >> "$OUT/totals"
done < "$OUT/list"
awk -F "$TAB" '{ n++; ml += $1; al += $2; mx += $3; ax += $4; if ($5 ~ /game over/) { if ($1 > $2) w++; else l++ } }
     END { printf "%d matches: mod left %d, ai left %d, mod lost %d, ai lost %d; ended early: %d won, %d lost\n", n, ml, al, mx, ax, w, l }' "$OUT/totals"
