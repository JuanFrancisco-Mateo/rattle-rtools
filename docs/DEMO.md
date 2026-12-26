# rtools in 3 minutes

Every command below was run against the `v0.2.0` release asset (`rtools-x86_64-linux`, 252,864 bytes, sha256 `3898d179c406b53d74d5dc28b2985f703d83c2e61e0c25cd2d40f3ab3283e140`, ELF 64-bit LSB static-pie, x86-64). The outputs are copied verbatim.

## Step 0 — download and check (20 s)

```console
$ curl -sSL -o rtools \
  https://github.com/JuanFrancisco-Mateo/rattle-rtools/releases/download/v0.2.0/rtools-x86_64-linux
$ chmod +x rtools
$ sha256sum rtools
3898d179c406b53d74d5dc28b2985f703d83c2e61e0c25cd2d40f3ab3283e140  rtools
$ file rtools
rtools: ELF 64-bit LSB pie executable, x86-64, version 1 (SYSV), static-pie linked, BuildID[xxHash]=fa710e8eb1a6cd99, not stripped
```

## Step 1 — the self-test (20 s)

```console
$ ./rtools --version
rtools 0.2.0

$ ./rtools --selftest
selftest 9/9 ok
```

It runs the MCP handler in-process, nine checks: `initialize`, `tools/list`, `stats`, `grep` with matches, `grep` with no matches, `grep` with an empty pattern, `ping`, unknown method (`-32601`), and a notification getting no reply. No network, no files.

## Step 2 — the CLI (40 s)

No client needed, just the binary:

```console
$ ./rtools cli stats "3 1 4 1 5"
count	5
sum	14
min	1
max	5
mean	2.8000

$ printf '10 20\n' | ./rtools cli stats -
count	2
sum	30
min	10
max	20
mean	15.0000

$ ./rtools cli grep uno "uno
dos
uno dos"
1: uno
3: uno dos

$ printf 'a\nb\n' | ./rtools cli grep b
2: b
```

`stats` and `grep` are the same code paths the MCP tools use. The errors are deliberate:

```console
$ ./rtools cli grep "" "a"
error: pattern vacío

$ ./rtools cli stats "1 x 2"
error: no es un entero: x
```

(That is the honest state of the messages: the strings inside the binary are in Spanish.)

## Step 3 — the MCP protocol over stdin (40 s)

A client sends one JSON object per line and reads one line back:

```console
$ printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/list"}' \
  '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"stats","arguments":{"text":"3 1 4 1 5"}}}' \
  '{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"grep","arguments":{"text":"uno\ndos\nuno dos","pattern":"uno"}}}' \
  '{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"grep","arguments":{"text":"a\nb","pattern":""}}}' \
  '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
  '{"jsonrpc":"2.0","id":6,"method":"ping"}' \
  | ./rtools
{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-06-18","capabilities":{"tools":{}},"serverInfo":{"name":"rtools","version":"0.2.0"}}}
{"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"stats","description":"Estadísticas (count, sum, min, max, mean) de los enteros de un texto.","inputSchema":{"type":"object","properties":{"text":{"type":"string","description":"Enteros separados por espacios o comas"}},"required":["text"]}},{"name":"grep","description":"Devuelve las líneas del texto que contienen un texto literal, numeradas desde 1.","inputSchema":{"type":"object","properties":{"text":{"type":"string"},"pattern":{"type":"string"}},"required":["text","pattern"]}}]}}
{"jsonrpc":"2.0","id":3,"result":{"content":[{"type":"text","text":"count\t5\nsum\t14\nmin\t1\nmax\t5\nmean\t2.8000"}],"isError":false}}
{"jsonrpc":"2.0","id":4,"result":{"content":[{"type":"text","text":"1: uno\n3: uno dos\n"}],"isError":false}}
{"jsonrpc":"2.0","id":5,"result":{"content":[{"type":"text","text":"pattern vacío"}],"isError":true}}
{"jsonrpc":"2.0","id":6,"result":{}}
```

Two details worth pointing out: the notification (no `id`) gets no answer, and `ping` answers `{"result":{}}`. `scripts/smoke.sh` is exactly this, with the expected fragments asserted.

## Step 4 — wire it into a client (30 s)

Any stdio MCP client takes a command and its arguments:

```json
{
  "mcpServers": {
    "rtools": { "command": "/path/to/rtools" }
  }
}
```

Hermes:

```console
$ hermes mcp add rtools --command /path/to/rtools
$ hermes mcp test rtools
Transport: stdio → /path/to/rtools
✓ Connected (1594ms)
✓ Tools discovered: 2
```

(That connection check was recorded on 2026-12-25 with Hermes on Windows, the binary inside WSL Ubuntu.)

On Windows with the binary living in WSL Ubuntu:

```bash
hermes mcp add rtools --command wsl.exe --args -d Ubuntu -e /path/to/rtools
```

(`-e` keeps clients built on argparse from eating arguments that start with `-`.)

## Step 5 — the 30 seconds that matter: where the proof is (30 s)

`src/stats.rt` is 13 lines, and two of them are the contract:

```rattle
#[total]
pub fn sum(items: &[u64]) -> u64
    requires fits { specs.total items.now < 2 ^ 64 }
    ensures { result ≡ specs.total items.now }
```

`src/grep.rt` does the same for the literal search:

```rattle
#[total]
pub fn line_has(line: &[u8], pattern: &[u8]) -> bool
    requires nonempty { 0 < length pattern.now }
    ensures { result ≡ specs.contains pattern.now line.now }
```

The proofs live in `proofs/Lib.antt` (`total-append`, `contains-hit`, `contains-miss`, the answers to the generated goals) and `proofs/Invariants.antt` (one loop invariant per loop). The build runs the checker; there is no `--unproved`.

Now the honest part, said out loud: the JSON parser, the MCP loop, the CLI and `mean`/`min`/`max`/`count` are in Rattle's Rust dialect. The verdict covers them for memory safety — no undefined behaviour, checked operations panic instead of corrupting — but **they have no functional contract**. What they return is fixed by the tests, not by a proof. `docs/VERIFICACION.md` has the full list of what is and is not claimed.
