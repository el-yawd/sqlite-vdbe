//! Build and run SQLite bytecode programs directly.
//!
//! SQLite compiles every SQL statement into a program for its virtual
//! machine, the VDBE (Virtual DataBase Engine), and runs that. This crate
//! lets you write those programs yourself, without SQL: for a language or
//! query engine that compiles to SQLite bytecode, for testing the VDBE, or
//! for learning how SQLite works. It bundles SQLite 3.55.0.
//!
//! ```
//! use sqlite_vdbe::{Connection, Insn, StepResult};
//!
//! let mut conn = Connection::open_in_memory()?;
//! let mut b = conn.new_program()?;
//!
//! // Count down from 3, returning one row per step.
//! let n = b.alloc_register();
//! b.add(Insn::Integer { value: 3, dest: n });
//! let top = b.label_here();
//! let done = b.make_label();
//! b.add(Insn::IfNot { src: n, target: done, jump_if_null: true });
//! b.add(Insn::ResultRow { start: n, count: 1 });
//! b.add(Insn::AddImm { dest: n, value: -1 });
//! b.add(Insn::Goto { target: top });
//! b.resolve_label(done);
//! b.add(Insn::Halt);
//!
//! let mut program = b.finish(1)?;
//! let mut rows = Vec::new();
//! while program.step()? == StepResult::Row {
//!     rows.push(program.column_int(0));
//! }
//! assert_eq!(rows, [3, 2, 1]);
//! # Ok::<(), sqlite_vdbe::Error>(())
//! ```
//!
//! # The program model
//!
//! A program is a list of instructions ([`Insn`]), run from the first. Each
//! names its operands with handles that only a [`ProgramBuilder`] makes:
//!
//! - **Registers** ([`Reg`]) hold one value each ([`Value`]: NULL, integer,
//!   real, text or blob) and start as NULL. [`alloc_register`] gives one,
//!   [`alloc_registers`] a run (`first + n` is the n-th).
//! - **Cursors** ([`Cursor`]) point into a b-tree: a table, an index (ordered
//!   by a [`KeyInfo`]), a sorter or a pseudo-table. [`alloc_cursor`] gives
//!   one; an `Open*` instruction opens it.
//! - **Labels** ([`Label`]) are jump targets: [`make_label`] for a place not
//!   added yet ([`resolve_label`] fixes it later), [`label_here`] for the
//!   next instruction.
//!
//! `ResultRow` makes [`Program::step`] return [`StepResult::Row`]; read the
//! row with `column_*`, then step again. `Halt` ends the program.
//! [`Program::instructions`] and `Display` show it as SQLite's `EXPLAIN`
//! does.
//!
//! Each `Insn` documents its fields; SQLite's own reference for every
//! opcode is <https://sqlite.org/opcode.html>. [`Insn::Raw`] emits any
//! opcode with raw operands, without the checks below.
//!
//! # What `finish` checks
//!
//! The VDBE trusts its program: a wrong operand is not an error but a
//! crash or a wrong answer. [`ProgramBuilder::finish`] rejects, with
//! [`Error::InvalidInsn`] or [`Error::Function`], the mistakes SQLite would
//! act on unchecked, among them:
//!
//! - a register or cursor this builder did not allocate, or a register run
//!   past the end of an allocation;
//! - `Column` on a cursor never opened, past its columns, or on a sorter;
//! - overlapping registers where SQLite needs them apart (a function's
//!   result and its arguments, `Move`'s source and destination);
//! - malformed lists (an empty affinity list, `Copy` of 0 registers) and
//!   out-of-range parameters;
//! - instruction pairs SQLite requires (`SeekScan` before `SeekGE`) and
//!   functions that do not exist or are not callable that way.
//!
//! What it cannot check is what only happens at run time: reading a
//! cursor after `Close`, an `AggInverse` of a row no `AggStep` added, or a
//! program that never halts. Those are the caller's to get right, as each
//! instruction's documentation says. A crash from a program that passes
//! `finish` and breaks none of those rules is a bug in this crate; please
//! report it (see `SECURITY.md`).
//!
//! # SQL
//!
//! [`Connection::prepare`] compiles SQL as usual, into the same [`Program`]
//! type, which is handy for setting up tables or checking a built program
//! against the SQL it implements. A built program reads bound parameters
//! with `Insn::Variable` ([`Program::bind`]).
//!
//! # Threads
//!
//! SQLite is compiled in multi-thread mode: connections on different
//! threads are independent. [`Connection`], [`ProgramBuilder`] and
//! [`Program`] are neither `Send` nor `Sync`, so each stays on the thread
//! that created it.
//!
//! [`alloc_register`]: ProgramBuilder::alloc_register
//! [`alloc_registers`]: ProgramBuilder::alloc_registers
//! [`alloc_cursor`]: ProgramBuilder::alloc_cursor
//! [`make_label`]: ProgramBuilder::make_label
//! [`resolve_label`]: ProgramBuilder::resolve_label
//! [`label_here`]: ProgramBuilder::label_here

#![warn(missing_docs)]

pub mod connection;
pub mod error;
mod ffi;
pub mod handles;
pub mod insn;
pub mod key_info;
pub mod program;
pub mod value;

// Re-export main types at crate root
pub use connection::Connection;
pub use error::{Error, Result};
pub use handles::{Cursor, Label, Reg};
pub use insn::{Affinity, CmpFlags, Insn, P4, RawOpcode};
pub use key_info::{Collation, KeyField, KeyInfo};
pub use program::{Address, InsnRecord, Program, ProgramBuilder, StepResult};
pub use value::Value;

pub use connection::OpenFlags;
pub use value::ValueType;

/// SQLite's primary result codes, as returned by [`Error::sqlite_code`]
/// (see <https://sqlite.org/rescode.html>).
///
/// [`Error::sqlite_code`]: crate::Error::sqlite_code
pub mod codes {
    /// Successful result
    pub const SQLITE_OK: i32 = 0;
    /// Generic error
    pub const SQLITE_ERROR: i32 = 1;
    /// Internal logic error in SQLite
    pub const SQLITE_INTERNAL: i32 = 2;
    /// Access permission denied
    pub const SQLITE_PERM: i32 = 3;
    /// Callback routine requested an abort
    pub const SQLITE_ABORT: i32 = 4;
    /// The database file is locked
    pub const SQLITE_BUSY: i32 = 5;
    /// A table in the database is locked
    pub const SQLITE_LOCKED: i32 = 6;
    /// A malloc() failed
    pub const SQLITE_NOMEM: i32 = 7;
    /// Attempt to write a readonly database
    pub const SQLITE_READONLY: i32 = 8;
    /// Operation terminated by sqlite3_interrupt()
    pub const SQLITE_INTERRUPT: i32 = 9;
    /// Some kind of disk I/O error occurred
    pub const SQLITE_IOERR: i32 = 10;
    /// The database disk image is malformed
    pub const SQLITE_CORRUPT: i32 = 11;
    /// Unknown opcode in sqlite3_file_control()
    pub const SQLITE_NOTFOUND: i32 = 12;
    /// Insertion failed because database is full
    pub const SQLITE_FULL: i32 = 13;
    /// Unable to open the database file
    pub const SQLITE_CANTOPEN: i32 = 14;
    /// Database lock protocol error
    pub const SQLITE_PROTOCOL: i32 = 15;
    /// Internal use only
    pub const SQLITE_EMPTY: i32 = 16;
    /// The database schema changed
    pub const SQLITE_SCHEMA: i32 = 17;
    /// String or BLOB exceeds size limit
    pub const SQLITE_TOOBIG: i32 = 18;
    /// Abort due to constraint violation
    pub const SQLITE_CONSTRAINT: i32 = 19;
    /// Data type mismatch
    pub const SQLITE_MISMATCH: i32 = 20;
    /// Library used incorrectly
    pub const SQLITE_MISUSE: i32 = 21;
    /// Uses OS features not supported on host
    pub const SQLITE_NOLFS: i32 = 22;
    /// Authorization denied
    pub const SQLITE_AUTH: i32 = 23;
    /// Not used
    pub const SQLITE_FORMAT: i32 = 24;
    /// Parameter index out of range
    pub const SQLITE_RANGE: i32 = 25;
    /// File opened that is not a database file
    pub const SQLITE_NOTADB: i32 = 26;
}

#[cfg(test)]
mod constants_tests;
#[cfg(test)]
mod vm_steps_tests;
