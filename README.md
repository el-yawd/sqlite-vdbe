# sqlite-vdbe

[![crates.io](https://img.shields.io/crates/v/sqlite_vdbe.svg)](https://crates.io/crates/sqlite_vdbe)
[![docs.rs](https://docs.rs/sqlite_vdbe/badge.svg)](https://docs.rs/sqlite_vdbe)
[![CI](https://github.com/el-yawd/sqlite-vdbe/actions/workflows/ci.yml/badge.svg)](https://github.com/el-yawd/sqlite-vdbe/actions/workflows/ci.yml)

Build and run SQLite bytecode programs directly, without SQL.

SQLite compiles every SQL statement into a program for its virtual machine,
the VDBE, and runs that. This crate lets you write those programs yourself:
for a language or query engine that compiles to SQLite bytecode, for testing
the VDBE, or for learning how SQLite works. SQLite 3.55.0 is bundled.

```toml
[dependencies]
sqlite_vdbe = "0.1"
```

## Example

```rust
use sqlite_vdbe::{Connection, Insn, StepResult};

fn main() -> sqlite_vdbe::Result<()> {
    let mut conn = Connection::open_in_memory()?;
    let mut b = conn.new_program()?;

    // Count down from 3, returning one row per step.
    let n = b.alloc_register();
    b.add(Insn::Integer { value: 3, dest: n });
    let top = b.label_here();
    let done = b.make_label();
    b.add(Insn::IfNot { src: n, target: done, jump_if_null: true });
    b.add(Insn::ResultRow { start: n, count: 1 });
    b.add(Insn::AddImm { dest: n, value: -1 });
    b.add(Insn::Goto { target: top });
    b.resolve_label(done);
    b.add(Insn::Halt);

    let mut program = b.finish(1)?;
    while program.step()? == StepResult::Row {
        println!("{}", program.column_int(0)); // 3, 2, 1
    }
    Ok(())
}
```

More in [`examples/`](examples): reading a table created with SQL, sorting
with a collation, and printing a program as SQLite's `EXPLAIN` does.

## What you get

- **Every VDBE instruction** as a variant of `Insn`, with named fields:
  arithmetic, comparisons with affinity, tables and indexes, sorters, SQL
  functions and aggregates, coroutines, bloom filters, and more.
- **Typed handles.** Registers (`Reg`), cursors (`Cursor`) and jump targets
  (`Label`) come from the builder, so they cannot be mixed up.
- **Checks before running.** The VDBE trusts its program: a wrong operand
  is a crash, not an error. `ProgramBuilder::finish` rejects the mistakes
  SQLite would act on unchecked, such as an unallocated register, a column
  past the cursor's columns, or an unknown function.
- **SQL too.** `Connection::prepare` runs ordinary SQL, which is handy for
  setting up tables or checking a program against the SQL it implements.

The crate is tested against SQLite itself: property tests compare built
programs with the equivalent SQL, or with a model, over many generated
cases.

## Requirements

- Rust 1.93 or newer.
- A C compiler, to build the bundled SQLite.

## Thread safety

SQLite is compiled in multi-thread mode: connections on different threads are
independent. `Connection`, `ProgramBuilder` and `Program` are neither `Send`
nor `Sync`, so each stays on the thread that created it.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Security issues: [SECURITY.md](SECURITY.md).

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option.

Unless you explicitly state otherwise, any contribution intentionally
submitted for inclusion in this crate by you, as defined in the Apache-2.0
license, shall be dual licensed as above, without any additional terms or
conditions.

The bundled SQLite is in the [public domain](https://sqlite.org/copyright.html).
