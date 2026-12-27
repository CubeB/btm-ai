#!/bin/sh
# Links a handler module (btm's specs/hooks.md, section 2): relocatable, with no stack or table of its own. rustc passes
# flags for a module of the other kind, which go.
z=
flavor=
for a in "$@"; do
  shift
  if [ -n "$z" ]; then
    z=
    case "$a" in stack-size=*) ;; *) set -- "$@" -z "$a" ;; esac
    continue
  fi
  if [ -n "$flavor" ]; then flavor=; continue; fi
  case "$a" in
    -z) z=1 ;;
    -flavor) flavor=1 ;; # rustc's word to an LLD it takes this for
    --stack-first|--no-stack-first|--allow-undefined|--no-entry|--export=__heap_base|--export=__data_end|-zstack-size=*) ;;
    *) set -- "$@" "$a" ;;
  esac
done
exec wasm-ld "$@" --experimental-pic -shared --import-memory
