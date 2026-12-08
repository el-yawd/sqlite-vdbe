# Contributing

Thanks for helping! This crate exposes SQLite's bytecode engine, which
trusts its input: a wrong operand is not an error, it is a crash or a wrong
answer. So the bar for a change is a test that would catch it being wrong.

## Setup

- Rust: the toolchain is pinned in `rust-toolchain.toml` (it is also the
  MSRV); `rustup` installs it on first use.
- A C compiler: `build.rs` compiles the bundled SQLite with
  [`cc`](https://docs.rs/cc).

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets && cargo test --doc
```

CI runs the same on Linux, macOS and Windows.

## Layout

| Path | What |
|---|---|
| `src/insn.rs` | `Insn`: one variant per instruction, and how its fields map to SQLite's operands (P1–P5) |
| `src/program.rs` | `ProgramBuilder` (emits instructions, validates them in `finish`) and `Program` (runs them) |
| `src/key_info.rs`, `src/value.rs`, `src/error.rs`, `src/connection.rs` | the rest of the public API |
| `c/vdbe_rust.c` | C helpers compiled into the amalgamation, for what needs SQLite internals (KeyInfo, FuncDef, label resolution, ...) |
| `c/sqlite/` | the SQLite amalgamation, vendored as is; do not edit |
| `tests/ephyra_*.rs` | property tests |
| `tests/*_test.rs` | example-based tests |

`build.rs` compiles `sqlite3.c` and `vdbe_rust.c` as one file with
`SQLITE_PRIVATE` empty, so the helpers can call SQLite's internal functions.

## Changing an instruction

1. Read SQLite's documentation comment for the opcode (`/* Opcode: ... */` in
   `c/sqlite/sqlite3.c`) and its `case OP_...:` code. The comment is not
   always right; the code is.
2. Map each field to the operand SQLite reads it from. If SQLite needs an
   object in P4 (a KeyInfo, a FuncDef, ...), build it in `c/vdbe_rust.c`.
3. If SQLite only `assert`s something the caller must get right (a register
   range, the instruction that must follow, a cursor kind), reject it in
   `ProgramBuilder::finish` with `Error::InvalidInsn` rather than documenting
   it: release builds of SQLite do not check asserts.
4. Test it (below), and add an entry to `CHANGELOG.md` under `Unreleased`.

## Tests

Every behaviour change needs a test that fails without it. Prefer a
property test with an independent oracle:

- **SQL**: SQLite's own SQL computes the same thing, through
  `Connection::prepare` (see `tests/ephyra_sql_oracle.rs`,
  `tests/ephyra_functions.rs`).
- **A model**: a small Rust model of the behaviour (see
  `tests/ephyra_index.rs`, `tests/ephyra_sets.rs`).
- **No crash**: anything that could crash goes in `tests/ephyra_no_crash.rs`,
  which runs each case in a child process.

Property tests use [ephyra](https://github.com/datadog-labs/ephyra) and read
these environment variables:

| Variable | Effect |
|---|---|
| `EPHYRA_TESTS` | number of cases |
| `EPHYRA_BUDGET_MS` | time budget per property |
| `EPHYRA_SEED` | seed, for a reproducible run |
| `EPHYRA_FAILURES` | distinct failures to collect before stopping |
| `EPHYRA_REPLAY` | replay a reported failure (its report prints this line) |

A failure is saved under `.ephyra/regressions/` (not committed) and replayed
on the next run until it passes.

A long run of one property:

```sh
EPHYRA_TESTS=100000000 EPHYRA_BUDGET_MS=60000 cargo test --release --test ephyra_index
```

Before submitting a fix, check that the test catches the bug: undo the fix
and watch the test fail.

## Updating the bundled SQLite

Opcode numbers and internal constants change between SQLite versions, and a
stale copy fails silently. After replacing `c/sqlite/sqlite3.{c,h}`:

1. Regenerate the `RawOpcode` enum from the `#define OP_*` lines of the
   `opcodes.h` section of `sqlite3.c`, and update the `P4_*` constants in
   `src/ffi.rs` from `vdbe.h`.
2. Diff the `/* Opcode: ... */` comments and `case OP_...:` code between the
   two versions, and update each `Insn` whose operands changed.
3. `cargo test`. `tests/constants_test.rs` compares every `RawOpcode` and
   `P4_*` value with the compiled SQLite.

The weekly scheduled workflow reports when sqlite.org lists opcodes that
`RawOpcode` lacks.

## Pull requests

- One change per pull request, based on `main`.
- `cargo fmt`, clippy and the tests pass (CI checks them).
- Breaking changes are listed under `Changed` in `CHANGELOG.md`.

## Releasing (maintainers)

1. Move the `Unreleased` section of `CHANGELOG.md` under the new version,
   with the date, and update the links at the bottom.
2. Bump `version` in `Cargo.toml` (and the version in `README.md`).
3. Merge, then tag the merge commit `vX.Y.Z` and push the tag. The publish
   workflow checks the tag against `Cargo.toml` and the changelog, runs the
   tests and publishes to crates.io.

## License

Unless you explicitly state otherwise, any contribution intentionally
submitted for inclusion in this crate by you, as defined in the Apache-2.0
license, shall be dual licensed as below, without any additional terms or
conditions.

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option.
