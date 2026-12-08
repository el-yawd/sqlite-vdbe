//! Typed handles for registers, cursors and jump targets.
//!
//! The VDBE addresses all three with plain integers, so a cursor number in a
//! register's place is still a valid program, just a wrong one. These types
//! keep them apart: they come only from a [`ProgramBuilder`], so an
//! instruction can only name a register, cursor or label the builder made.
//!
//! [`ProgramBuilder`]: crate::ProgramBuilder

use std::fmt;
use std::ops::Add;

/// A register: one memory cell of the VDBE, holding one value.
///
/// Get one with [`ProgramBuilder::alloc_register`], or a run of them with
/// [`ProgramBuilder::alloc_registers`] and `first + n` for the n-th.
///
/// [`ProgramBuilder::alloc_register`]: crate::ProgramBuilder::alloc_register
/// [`ProgramBuilder::alloc_registers`]: crate::ProgramBuilder::alloc_registers
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Reg(pub(crate) i32);

impl Reg {
    /// The register's number, as SQLite's `EXPLAIN` shows it (from 1).
    pub const fn index(self) -> i32 {
        self.0
    }
}

/// The register `n` places after this one, in a run from
/// [`ProgramBuilder::alloc_registers`](crate::ProgramBuilder::alloc_registers).
impl Add<i32> for Reg {
    type Output = Reg;

    fn add(self, n: i32) -> Reg {
        Reg(self.0 + n)
    }
}

impl fmt::Display for Reg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "r[{}]", self.0)
    }
}

/// A cursor: a position in a table, index, sorter or pseudo-table, opened by
/// an `Open*` instruction.
///
/// Get one with [`ProgramBuilder::alloc_cursor`](crate::ProgramBuilder::alloc_cursor).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Cursor(pub(crate) i32);

impl Cursor {
    /// The cursor's number, as SQLite's `EXPLAIN` shows it (from 0).
    pub const fn index(self) -> i32 {
        self.0
    }
}

impl fmt::Display for Cursor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cursor {}", self.0)
    }
}

/// A jump target.
///
/// - [`ProgramBuilder::make_label`] makes one for a place not added yet
///   (a forward jump); [`ProgramBuilder::resolve_label`] then fixes it to
///   the next instruction added.
/// - [`ProgramBuilder::label_here`] makes one already fixed there (for a
///   backward jump, such as a loop's top).
/// - An [`Address`] converts into a label that jumps to it.
///
/// [`ProgramBuilder::make_label`]: crate::ProgramBuilder::make_label
/// [`ProgramBuilder::resolve_label`]: crate::ProgramBuilder::resolve_label
/// [`ProgramBuilder::label_here`]: crate::ProgramBuilder::label_here
/// [`Address`]: crate::Address
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Label(pub(crate) i32);

impl From<crate::Address> for Label {
    fn from(addr: crate::Address) -> Label {
        Label(addr.index())
    }
}
