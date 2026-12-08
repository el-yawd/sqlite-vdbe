# Changelog

All notable changes to this crate are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the crate
follows [Semantic Versioning](https://semver.org/) (before 1.0, a minor
version may break the API).

## [Unreleased]

The road to 0.1.0: every `Insn` was audited against SQLite's own opcode
documentation, each fix is backed by a property test, and instructions that
SQLite would run out of bounds are rejected by `ProgramBuilder::finish`.

### Added

- Property tests with [ephyra](https://github.com/datadog-labs/ephyra),
  checked against SQLite's own SQL or a model, and a crash probe that runs
  each instruction in a child process.
- `Connection::prepare` and `Program::bind`: run SQL, and bind parameters to
  `Variable` in built programs.
- `KeyInfo`, `KeyField` and `Collation`: index key order (collation and
  ASC/DESC per field), used by `OpenEphemeralIndex`, `OpenAutoindex`,
  `OpenReadIndex`, `OpenWriteIndex`, `ReopenIdx`, `SorterOpen` and `Compare`.
- `CmpFlags` and `Affinity` for the comparison instructions.
- `Insn::HaltWithMessage`.
- SQL functions and aggregates by name: `Function`, `PureFunc`, `AggStep`,
  `AggInverse`, `AggFinal`, `AggValue`.
- `Error::InvalidInsn` and `Error::Function`, returned by `finish` for
  malformed instructions (an empty affinity list, overlapping registers, a
  `Column` past its cursor's columns, a `Variable` outside 1..=32766, a
  `SeekScan` without a `SeekGE`, ...).
- `Program::instructions` lists the program as SQLite's `EXPLAIN` does.

### Changed

- The bundled SQLite is 3.55.0, compiled in multi-thread mode
  (`SQLITE_THREADSAFE=2`).
- Breaking: many `Insn` variants changed shape to carry what SQLite needs:
  `Affinity`, `MakeRecord`, `Blob`, `String`, `BeginSubrtn`, `OpenRead`,
  `OpenWrite`, `OpenAutoindex`, `SorterOpen`, `SorterData`, `Compare`,
  `CollSeq`, `HaltIfNull`, `SeekScan`, `ReopenIdx` and the function and
  aggregate instructions.
- Never-written registers read as NULL (they read garbage before).
- A NaN loaded with `Real` is NULL, as everywhere else in SQLite.

### Fixed

- Operands SQLite reads from a different slot than the crate wrote:
  key counts of `Seek*`, `Found`, `NotFound`, `NoConflict`, `IfNoHope`,
  `Idx*`, `SorterCompare`, `Filter`, `FilterAdd`, `RowSetTest`; `AggStep`,
  `AggValue`, `HaltIfNull`, `JournalMode`, `BeginSubrtn`.
- Crashes from safe code: `IdxDelete` of a missing key, `SorterData` with
  cursor 0 closed, `OpenDup` of a non-ephemeral cursor, labels in operands
  SQLite does not resolve (`Jump`, `InitCoroutine`, `SorterCompare`,
  `SequenceTest`, `SeekScan`), `OpenRead`/`OpenWrite` without a column
  count, `Variable`/`bind` on built programs.
- `String8` with a NUL byte, empty blobs, a double free in `add_op4_str`,
  and step error messages.

### Removed

- Variants for schema, virtual-table and trigger internals the crate cannot
  support (`VOpen`, `Program`, `ParseSchema`, ...), and `AggStep1`
  (SQLite's internal form of `AggStep`).

## [0.0.3] - 2026-02-17

Earlier releases have no changelog.

[Unreleased]: https://github.com/el-yawd/sqlite-vdbe/compare/v0.0.3...HEAD
[0.0.3]: https://github.com/el-yawd/sqlite-vdbe/releases/tag/v0.0.3
