# Changelog

All notable changes to this crate are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the crate
follows [Semantic Versioning](https://semver.org/) (before 1.0, a minor
version may break the API).

## [Unreleased]

### Added

- `Program::vm_steps`: the number of instructions a program has executed,
  in 64 bits. SQLite's own counter (`SQLITE_STMTSTATUS_VM_STEP`) is 32 bits
  and wraps after about 4.3 billion steps; this one counts the blocks of
  2^30 steps with a progress handler, installed only while `step` runs, so
  `step` replaces any progress handler set on the connection.
- SQLite's math functions (`sqrt`, `floor`, `ceil`, `pow`, `ln`, `log`,
  `exp`, `mod`, `pi`, the trigonometric functions, ...): the bundled SQLite
  is now built with `SQLITE_ENABLE_MATH_FUNCTIONS`, so `Function` can call
  them.

## [0.1.1] - 2026-12-08

### Added

- `Insn::IsTypeReg`: jump on the type of the value in a register (`IsType`
  with P1 = -1), which typed cursors could no longer express.

### Fixed

- `IsType` left P4 unset, so for a column past the end of the row SQLite
  computed its type as `1 << -1`. It is now NULL, as `Column` reads it.
  `finish` rejects `IsType` on a cursor that is never opened.

## [0.1.0] - 2026-12-08

Tagged but not published to crates.io (the publish token had expired); 0.1.1
is the first release on crates.io with these changes.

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
  `SeekScan` without a `SeekGE`, a register or cursor the builder did not
  allocate, a `Move` of 0 or overlapping registers, ...).
- `Program::instructions` lists the program as SQLite's `EXPLAIN` does.
- Documentation for every public item (`missing_docs` is enforced), a
  rewritten crate overview (the program model, what `finish` checks), and
  examples `read_table` and `sort`.
- Typed handles `Reg`, `Cursor` and `Label`, made only by a builder
  (`alloc_register(s)`, `alloc_cursor`, `make_label`, and the new
  `label_here`); `Reg + n` addresses a run of registers.
- `ValueType` (`Program::column_type`, `Value::value_type`), `OpenFlags`
  (`Connection::open_with_flags`), and SQLite's result codes in `codes`.

### Changed

- Licensed under MIT OR Apache-2.0 (was MIT).
- The bundled SQLite is 3.55.0, compiled in multi-thread mode
  (`SQLITE_THREADSAFE=2`).
- Breaking: every register, cursor and jump target field of `Insn` takes a
  `Reg`, `Cursor` or `Label` instead of an `i32`; `Address` keeps its number
  private (`Address::index`). `Cast` takes an `Affinity`.
- Breaking: `Copy` and `Move` take the number of registers (`count` ≥ 1);
  `Copy` copied one register more than `count`.
- Breaking: `Program::column_type` returns `ValueType`;
  `Connection::open_with_flags` takes `OpenFlags`.
- `Insn`, `Error`, `RawOpcode`, `Affinity` and `Collation` are
  `#[non_exhaustive]`.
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

- The `ffi` module (now private), the `add_op*` and `change_p5` builder
  methods, `jump_here` (use labels), the `Opcode` alias, the `raw_ptr`
  accessors, `Program::state`, `Program::register_count` and the
  `set_register_*`/`get_register_*` methods, the `SQLITE_*` re-exports at
  the crate root (see `codes`), and `Error` variants nothing returned.
- `Insn::Init` is rejected by `finish`: every program starts with one.
- Variants for schema, virtual-table and trigger internals the crate cannot
  support (`VOpen`, `Program`, `ParseSchema`, ...), and `AggStep1`
  (SQLite's internal form of `AggStep`).

## [0.0.3] - 2026-02-17

Earlier releases have no changelog.

[Unreleased]: https://github.com/el-yawd/sqlite-vdbe/compare/v0.1.1...HEAD
[0.1.1]: https://github.com/el-yawd/sqlite-vdbe/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/el-yawd/sqlite-vdbe/compare/v0.0.3...v0.1.0
[0.0.3]: https://github.com/el-yawd/sqlite-vdbe/releases/tag/v0.0.3
