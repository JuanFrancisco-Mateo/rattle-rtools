# rtools

An MCP server over stdio written in [Rattle](https://github.com/anthropics/rattle) — Anthropic's Rust-like language with machine-checked safety (research preview, Dec 2026). Two tools, `stats` and `grep`, each with a machine-checked kernel.

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Latest release](https://img.shields.io/github/v/release/JuanFrancisco-Mateo/rattle-rtools)](https://github.com/JuanFrancisco-Mateo/rattle-rtools/releases/latest)

## What it is

`rtools` is a 247 KB statically linked x86-64 Linux binary that speaks MCP (JSON-RPC 2.0, one message per line on stdin/stdout). An MCP client (Hermes, Claude Desktop, any stdio client) launches it as a child process and gets:

| tool | input | output |
|---|---|---|
| `stats` | `text`: `u64` integers separated by spaces or commas | `count`, `sum`, `min`, `max`, `mean` (TSV) |
| `grep` | `text`, `pattern` | lines of `text` that contain the literal `pattern`, numbered from 1 |

Known limits: unsigned `u64` only; if the sum overflows `u64` the call returns an error (`isError: true`); `grep` stops after 200 lines and an empty pattern is an error; the minimal JSON parser only decodes ASCII `\uXXXX`.

## Demo (real output)

The binary also has a CLI and a self-test, so you can watch it work without a client:

```console
$ ./rtools --selftest
selftest 9/9 ok

$ ./rtools cli stats "3 1 4 1 5"
count	5
sum	14
min	1
max	5
mean	2.8000

$ ./rtools cli grep uno "uno
dos
uno dos"
1: uno
3: uno dos

$ printf 'a\nb\n' | ./rtools cli grep b
2: b

$ ./rtools cli grep "" "a"
error: pattern vacío
```

And the same thing over MCP, four JSON lines in, four lines out:

```console
$ printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"stats","arguments":{"text":"3 1 4 1 5"}}}' \
  '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"grep","arguments":{"text":"uno\ndos\nuno dos","pattern":"uno"}}}' \
  '{"jsonrpc":"2.0","id":4,"method":"ping"}' \
  | ./rtools
{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-06-18","capabilities":{"tools":{}},"serverInfo":{"name":"rtools","version":"0.2.0"}}}
{"jsonrpc":"2.0","id":2,"result":{"content":[{"type":"text","text":"count\t5\nsum\t14\nmin\t1\nmax\t5\nmean\t2.8000"}],"isError":false}}
{"jsonrpc":"2.0","id":3,"result":{"content":[{"type":"text","text":"1: uno\n3: uno dos\n"}],"isError":false}}
{"jsonrpc":"2.0","id":4,"result":{}}
```

An empty pattern is an error, not an empty list:

```console
$ echo '{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"grep","arguments":{"text":"a\nb","pattern":""}}}' | ./rtools
{"jsonrpc":"2.0","id":5,"result":{"content":[{"type":"text","text":"pattern vacío"}],"isError":true}}
```

There is a browser-based walkthrough in [`docs/demo.html`](docs/demo.html) (self-contained, double-click to open) and a 3-minute script in [`docs/DEMO.md`](docs/DEMO.md).

## Quickstart

```bash
# 1. Download the release binary (x86-64 Linux, ~250 KB, static)
curl -sSL -o rtools https://github.com/JuanFrancisco-Mateo/rattle-rtools/releases/download/v0.2.0/rtools-x86_64-linux
chmod +x rtools

# 2. Try it locally
./rtools --selftest && ./rtools cli stats "3 1 4 1 5"

# 3. Register it in an MCP client (any stdio client)
```

JSON fragment for a client that reads an `mcpServers` map (Claude Desktop, most stdio clients):

```json
{
  "mcpServers": {
    "rtools": { "command": "/path/to/rtools" }
  }
}
```

[Hermes](https://hermes-agent.nousresearch.com/docs):

```bash
hermes mcp add rtools --command /path/to/rtools
hermes mcp test rtools        # -> Connected, 2 tools
```

On Windows with the binary inside WSL Ubuntu, point the command at `wsl.exe`:

```bash
hermes mcp add rtools --command wsl.exe --args -d Ubuntu -e /path/to/rtools
```

(Use `-e` before the binary path so clients that build the command line with argparse do not swallow arguments starting with `-`.)

## What is proved

The crate is built with Rattle's `rattle_binary` rule: the build produces a **verdict** (`theorem` + `verdict`), not an `--unproved`.

| Piece | Where | Contract | Status |
|---|---|---|---|
| `stats::sum(items: &[u64]) -> u64` | [`src/stats.rt`](src/stats.rt) | `#[total]`, `requires fits { specs.total items.now < 2 ^ 64 }`, `ensures { result ≡ specs.total items.now }` | **machine-checked** — lemma `total-append` and the `for` loop invariant in [`proofs/Lib.antt`](proofs/Lib.antt) and [`proofs/Invariants.antt`](proofs/Invariants.antt); spec in [`specs/Lib.antt`](specs/Lib.antt) |
| `grep::line_has(line: &[u8], pattern: &[u8]) -> bool` | [`src/grep.rt`](src/grep.rt) | `#[total]`, `requires nonempty { 0 < length pattern.now }`, `ensures { result ≡ specs.contains pattern.now line.now }` | **machine-checked** — `specs.contains`, lemmas `contains-hit` / `contains-miss` and the `while` loop invariant (`grep-line_has`) |
| JSON parser, MCP loop, CLI, self-test, `mean`/`min`/`max`/`count`, output formatting | [`src/main.rs`](src/main.rs) | none | **safe, no functional spec** — the verdict covers absence of undefined behaviour; checked operations panic instead of corrupting memory. What it returns is what the tests say it returns, not what a proof says |
| The `requires` of `sum` at its call site (`tool_stats`) | `src/main.rs` + [`proofs/Lib.antt`](proofs/Lib.antt) | answered from the loop invariant `loop-i` (`now.checking ≡ total now.nums`) | answered — but the invariant is written by hand and the Rattle front end is in the trust base |

In one line: **two kernels proved, a whole server that is memory-safe but not specified.**

What the verdict does **not** say: that the program terminates (`main` does IO, so it is not `#[total]`), that it meets any end-to-end contract, anything about timing, memory or side channels, and it does not audit Rattle itself (AnTT, the front end, the machine model and the compiler binary are all in the trust base). [`docs/VERIFICACION.md`](docs/VERIFICACION.md) walks through this line by line.

## Build from source

Requires Linux x86-64, Bazelisk and a checkout of [anthropics/rattle](https://github.com/anthropics/rattle) next to this repo (`MODULE.bazel` points at `../rattle/rattle`):

```bash
ulimit -n 1048576
bazel build --jobs=4 //:rtools      # verdict + binary in bazel-bin/rtools/rtools
```

The build re-checks the proofs; there is no flag to skip them.

## Structure

```
BUILD.bazel              rattle_binary(name = "rtools", deps = ["@rattle//library/std"])
src/main.rs              Rust dialect: minimal JSON, MCP loop, CLI, self-test, stats, grep
src/stats.rt             Rattle with contract: sum (#[total])
src/grep.rt              Rattle with contract: line_has (#[total])
specs/Lib.antt           specs.total, specs.starts, specs.contains
proofs/Lib.antt          total-append, contains-hit/miss, goal answers, default tactic
proofs/Invariants.antt   loop invariants: stats-sum, tool_stats, grep-line_has
scripts/smoke.sh         end-to-end smoke test over stdio (6 checks)
docs/DEMO.md             3-minute walkthrough with real output
docs/VERIFICACION.md     what the verdict covers and what it does not
docs/demo.html           self-contained browser walkthrough
```

## License

MIT (see `LICENSE`).
