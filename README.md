# rattle-rtools

**Un servidor MCP por stdio escrito en [Rattle](https://github.com/anthropics/rattle)** — el lenguaje tipo Rust de Anthropic con comprobación mecánica de la seguridad (research preview, dic. 2026). Expone dos herramientas: `stats` y `grep`.

[![License](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

## Qué es

`rtools` es un ejecutable x86-64 Linux que habla el protocolo MCP (JSON-RPC 2.0 con mensajes separados por línea en stdin/stdout). Un cliente MCP (Hermes, Claude Desktop, cualquier otro) lo arranca como proceso hijo y obtiene:

| herramienta | entrada | salida |
|---|---|---|
| `stats` | `text`: enteros `u64` separados por espacios o comas | `count`, `sum`, `min`, `max`, `mean` (TSV) |
| `grep` | `text`, `pattern` | líneas del texto que contienen el literal `pattern`, numeradas desde 1 |

Límites conocidos: solo `u64` sin signo; si la suma no cabe en `u64` se devuelve un error (`isError: true`); `grep` corta en 200 líneas y el patrón vacío es un error; el parser JSON mínimo solo decodifica `\uXXXX` ASCII.

## Qué está demostrado

El crate se compila con la regla `rattle_binary` de Rattle: el build produce un **veredicto** (`theorem` + `verdict`), no un `--unproved`.

- `src/stats.rt` — `sum(items: &[u64]) -> u64` es `#[total]`, con contrato `requires specs.total items.now < 2^64` y `ensures result ≡ specs.total items.now`. La prueba está en `specs/Lib.antt` y `proofs/Lib.antt` (lema `total-append`) y `proofs/Invariants.antt` (invariante del bucle `for`).
- `src/main.rs` — el resto (JSON, bucle MCP, `grep`) está en el dialecto Rust de Rattle: es azúcar de código Rattle normal, así que el veredicto también cubre que **no hay comportamiento indefinido** y que las operaciones comprobadas (índices, overflow) panican en vez de corromper nada. No lleva contrato funcional: qué devuelve lo fijan los tests, no una prueba.
- El puente entre ambos: `tool_stats` mantiene el invariante de que su suma parcial es la suma de los números aceptados (invariante `loop-i` en `proofs/Invariants.antt`), y con él se contesta el objetivo `requires` del llamador al núcleo verificado.

## Uso

Un binario x86-64 Linux va adjunto a cada release. También se puede compilar (ver abajo).

```bash
$ printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/list"}' \
  '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"stats","arguments":{"text":"3 1 4 1 5"}}}' \
  | ./rtools
{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-06-18","capabilities":{"tools":{}},"serverInfo":{"name":"rtools","version":"0.1.0"}}}
...
{"jsonrpc":"2.0","id":3,"result":{"content":[{"type":"text","text":"count\t5\nsum\t14\nmin\t1\nmax\t5\nmean\t2.8000"}],"isError":false}}
```

Respuestas de `tools/call`:

```
stats  →  count	5
          sum	14
          min	1
          max	5
          mean	2.8000

grep   →  1: uno
          3: uno dos
```

### Registrarlo en un cliente MCP (ejemplo con Hermes)

Con Hermes en Windows y el binario dentro de WSL Ubuntu:

```bash
printf 'y\n' | hermes mcp add rtools \
  --command wsl.exe \
  --args -d Ubuntu -e /ruta/a/rtools
hermes mcp test rtools
```

En el `config.yaml` del cliente queda como cualquier servidor stdio:

```yaml
mcp_servers:
  rtools:
    command: /ruta/a/rtools
    enabled: true
```

(Nota: `wsl -d Ubuntu -- /ruta/rtools` también funciona; `-e` es solo para que los clientes que construyen la línea de órdenes con argparse no se coman los argumentos que empiezan por `-`.)

## Compilar

Requiere Linux x86-64, Bazelisk y un checkout de Rattle (el `MODULE.bazel` apunta a `../rattle/rattle`):

```bash
ulimit -n 1048576
bazel build --jobs=4 //:rtools      # veredicto + binario en bazel-bin/rtools/rtools
```

## Estructura

```
BUILD.bazel            rattle_binary(name = "rtools")
src/main.rs            dialecto Rust: JSON mínimo, MCP, stats, grep
src/stats.rt           Rattle con contrato: sum (#[total])
specs/Lib.antt         specs.total : List ℕ → ℕ
proofs/Lib.antt        total-append, default_tactic, respuesta al requires
proofs/Invariants.antt invariantes de los bucles con contrato
```

## Licencia

MIT (ver `LICENSE`).
