# What rtools proves — and what it does not

This is the honest version of the story, written from the inside. It is the document to read before quoting rtools as "verified" anywhere.

Sources for everything claimed about Rattle itself: `THREAT_MODEL.md` and `THREAT_MODEL_DETAILS.md` in the Rattle repository (commit `3237c1496`, 2026-12-17), plus the crate in this repo.

## 1. What the verdict guarantees

An `rtools` build is a verified build: the `rattle_binary` rule produces a verdict (`theorem` + `verdict`) alongside the executable. Per Rattle's own threat model, a proved build:

1. **Is about the MIR, not about the source.** The front end is not proved correct: the source language has no formal semantics yet, so the steps down to MIR are best effort. *"If the front end makes the wrong MIR, the proof is of a different program than the one you wrote."* In a Rust-dialect file like `src/main.rs` that weighs more, not less.
2. **Guarantees no undefined behaviour**, for any input and any schedule of its threads; meets `main`'s contract; does not panic where the contract says so; ends if `main` is `#[total]` and no thread is starved.
3. **Does not guarantee termination here.** Any syscall may block forever, and total code does no IO. `main` reads stdin and writes stdout, so it is not total and the termination clause does not apply.
4. **Is not a correctness proof of the server.** There is no end-to-end contract for `main`, the JSON parser, the MCP loop, the CLI or the formatting.

## 2. What is proved inside rtools

| Piece | Where | Contract | Verdict |
|---|---|---|---|
| `stats::sum(items: &[u64]) -> u64` | `src/stats.rt` | `#[total]`; `requires fits { specs.total items.now < 2 ^ 64 }`; `ensures { result ≡ specs.total items.now }` | **Demonstrated.** `specs.total` in `specs/Lib.antt`; lemma `total-append` and `default_tactic = (auto, total-append)` in `proofs/Lib.antt`; loop invariant `loop-x` (`now.total + total now.x-iterator ≡ total now.items.now`) in `proofs/Invariants.antt` |
| `grep::line_has(line: &[u8], pattern: &[u8]) -> bool` | `src/grep.rt` | `#[total]`; `requires nonempty { 0 < length pattern.now }`; `ensures { result ≡ specs.contains pattern.now line.now }` | **Demonstrated.** `specs.starts` and `specs.contains` in `specs/Lib.antt`; lemmas `contains-hit` and `contains-miss` plus the answers to the goals `grep-line_has-returns-then-starts_with` and `grep-line_has-returns` in `proofs/Lib.antt`; loop invariant `grep-line_has` (`loop-i`, `loop-i-measure = length line - now.i`) in `proofs/Invariants.antt` |
| The `requires` of `sum` at its call site (`tool_stats` in `src/main.rs`) | `proofs/Lib.antt` | `tool_stats-sum-sum-requires-clause-fits` is answered with `grind (known.loop-i.invariant, known.ranges-loop-i.checking, known.as_slice.ensures.value)` | **Answered, not assumed** — but `tool_stats` has no contract of its own: that `checking` equals the sum of the accepted numbers is stated by the loop invariant `loop-i`, which is written by hand over dialect code and its front end |
| Minimal JSON parser, MCP loop (`handle`, `main`), CLI, self-test, `mean`/`min`/`max`/`count`, output formatting | `src/main.rs` | none | **Safe, no functional spec.** The verdict covers absence of undefined behaviour and that checked operations (indexing, overflow) panic instead of corrupting memory. What the code returns is fixed by tests, not by a proof. `mean` uses floats, and no clause covers floats. |

Short version: **one function per tool is proved, and the server around them is memory-safe but unspecified.**

## 3. The trust base (all of it outside the proof)

Per Rattle's threat model, the following are trusted, not proved:

- **AnTT**, the proof checker: *"Its kernel and elaborator are new, and no person has read the kernel line by line."*
- **The front end**: source to MIR, best effort (see §1.1).
- **The definitions**: the MIR semantics, the program logic, the stdlib contracts.
- **The machine model**: *"our models of x86 and Linux, whose Lean version is tested… but not proven to match real systems"*, and *"is known to miss some rare executions, and our theorems say nothing about those."* The verdict is for x86-64-v3 and a kernel that behaves like Linux 6.18, with no debugger or third party touching memory, and file descriptors 0, 1 and 2 open at start-up. That last assumption fits a stdio server; nothing checks it.
- **The driver and the `rattle` executable**: the backend's source is verified, the binary you run is not.
- **The build**: Bazel, its rules and caches, SHA-256.

And Rattle's README calls itself a research preview, not audited.

## 4. The concrete holes in rtools

1. **The glue has no contract.** `stats` and `grep` in `src/main.rs` split lines, strip `\r`, number from 1, cut at 200 matches, format TSV and build JSON — all in the Rust dialect with no spec. The memory-safety verdict covers it; its behaviour does not. Evidence for the behaviour: a self-test (9 checks), the smoke script, and a 150-case differential run of `grep` against Python's `in` (0 mismatches) done during review. That is testing, not proof, and it says nothing about inputs outside those cases.
2. **Hand-written lemmas are inside the model.** `total-append`, `contains-hit`, `contains-miss` and the loop invariants are written by hand. They are reasonable — induction on the list, without unfolding `starts` — but their correctness is part of the model, and the model checker (AnTT) is not verified.
3. **The last review reused the verdict from cache.** `bazel build` reported the target up-to-date in 0.176 s: the theorem and verdict artifacts were produced by earlier runs over the same sources, and were not re-checked from scratch during the review. Both have the same sha256 as the published binary, so the executable that ships is the one the verdict covers — but "re-checked today from a cold cache" is not a claim that has been made since.
4. **Not verified against real hardware in any formal sense.** The x86/Linux model is trusted (§3), so nothing here proves the binary behaves on your machine beyond what the model says.
5. **Known defects, unfixed, non-blocking.** (a) A command-line argument that is not valid UTF-8 makes the **CLI** panic (`panicked: an argument isn't UTF-8`, exit 132); it is not memory unsafety and cannot be reached over MCP, where input is JSON text. (b) The glue contains a second literal-search helper used only by `--selftest`; it is not the path `tools/call grep` takes (that one calls the proved `grep::line_has`), but it is a copy that can drift.

## 5. What you may say, and what you may not

| Defensible | Do not claim |
|---|---|
| `sum` is machine-checked: total contract, `ensures result ≡ specs.total` | "the server is verified" / "the server is proved correct" |
| `line_has` is machine-checked: total contract, `ensures result ≡ specs.contains` | "every function has a formal proof" |
| The verdict covers the whole crate: no undefined behaviour, for any input | "no bugs" / "no security bugs" (contracts and front end are not proved; research preview, unaudited) |
| The glue is in Rattle's Rust dialect: memory-safe, checked operations panic instead of corrupting | "the glue is proved" |
| The `requires` of `sum` is answered at its call site with the loop invariant | "the caller is proved correct end to end" |
| A 247 KB static x86-64 Linux binary, MIT, no dependencies | "portable" outside x86-64 Linux (Rattle targets x86-64 Linux/musl) |
| An MCP server with a hand-written JSON parser and protocol loop | "compatible with any client" (Hermes tested; `prompts/list` and `resources/list` return empty lists) |
| `u64` only; overflow returns `isError`; empty `grep` pattern is an error | "`stats` validates its input" (a missing `text` returns `count 0`, not an error) |

One sentence for the public: **the verdict says the program has no undefined behaviour — it does not say the program is correct, or terminates, or is fast, or that the front end and the contracts have no bugs.**

## 6. Provenance of the published binary

- Asset: `rtools-x86_64-linux`, 252,864 bytes, ELF 64-bit LSB static-pie, x86-64, not stripped.
- `rtools.verdict` and the executable produced by the verified build have the same sha256 as the published asset: what you download is the binary the verdict describes.
- Rattle sources used: `github.com/anthropics/rattle` at commit `3237c1496`.
- The proofs are re-run by the build (`bazel build //:rtools`); there is no flag to ship an `--unproved` binary from this repo.
