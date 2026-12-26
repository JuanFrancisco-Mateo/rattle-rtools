#!/usr/bin/env bash
# Prueba de humo de rtools: manda el protocolo MCP por stdin y comprueba las respuestas.
# Uso: scripts/smoke.sh [ruta-al-binario]   (por defecto ./rtools-x86_64-linux)
set -u

BIN="${1:-./rtools-x86_64-linux}"
if [ ! -x "$BIN" ]; then
  echo "smoke fallo: no existe o no es ejecutable: $BIN" >&2
  exit 1
fi

OUT="$(
  printf '%s\n' \
    '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}' \
    '{"jsonrpc":"2.0","id":2,"method":"tools/list"}' \
    '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"stats","arguments":{"text":"3 1 4 1 5"}}}' \
    '{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"grep","arguments":{"text":"uno\ndos\nuno dos","pattern":"uno"}}}' \
    '{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"grep","arguments":{"text":"a\nb","pattern":""}}}' \
    '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
    '{"jsonrpc":"2.0","id":6,"method":"ping"}' \
    | "$BIN" 2>&1
)"
RC=$?

pass=0
fail=0

expect() {
  label="$1"
  missing=""
  shift
  for frag in "$@"; do
    case "$OUT" in
      *"$frag"*) ;;
      *) missing="$missing [$frag]" ;;
    esac
  done
  if [ -z "$missing" ]; then
    pass=$((pass + 1))
  else
    fail=$((fail + 1))
    echo "smoke fallo: $label — falta:$missing"
  fi
}

expect "initialize" '"name":"rtools"' '"version":"0.2.0"' '"protocolVersion":"2025-06-18"'
expect "tools/list" '"name":"stats"' '"name":"grep"'
expect "stats" 'count\t5' 'sum\t14' 'min\t1' 'max\t5' 'mean\t2.8000' '"isError":false'
expect "grep" '1: uno' '3: uno dos'
expect "grep patrón vacío" 'pattern vacío' '"isError":true'
expect "ping" '{"jsonrpc":"2.0","id":6,"result":{}}'

lines=$(printf '%s\n' "$OUT" | grep -c .)
if [ "$lines" -eq 6 ]; then
  pass=$((pass + 1))
else
  fail=$((fail + 1))
  echo "smoke fallo: se esperaban 6 respuestas (la notificación no responde), hay $lines"
fi

if [ "$RC" -eq 0 ]; then
  pass=$((pass + 1))
else
  fail=$((fail + 1))
  echo "smoke fallo: el binario salió con rc=$RC"
fi

total=$((pass + fail))
if [ "$fail" -ne 0 ]; then
  echo "smoke fallo ($pass/$total)"
  exit 1
fi
echo "smoke ok ($pass/$total)"
