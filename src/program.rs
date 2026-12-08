//! VDBE program building and execution
//!
//! This module provides the core types for building and executing VDBE programs:
//!
//! - [`ProgramBuilder`] - Build programs by adding instructions
//! - [`Program`] - Execute programs and retrieve results
//! - [`InsnRecord`] - Inspect recorded instructions for display/debugging
//!
//! # EXPLAIN Format Display
//!
//! The [`Program`] type implements [`Display`](std::fmt::Display) to output
//! bytecode in SQLite's `EXPLAIN` format:
//!
//! ```text
//! addr  opcode         p1    p2    p3    p4             p5  comment
//! ----  -------------  ----  ----  ----  -------------  --  -------------
//! 0     Init           0     4     0                    0   Start at 4
//! 1     Add            2     2     1                    0   r[1]=r[2]+r[2]
//! 2     ResultRow      1     1     0                    0   output=r[1]
//! 3     Halt           0     0     0                    0
//! ```
//!
//! Use [`ProgramBuilder::add_with_comment`] to attach comments to instructions.

use std::ffi::CString;
use std::fmt;
use std::marker::PhantomData;

use crate::error::{Error, Result};
use crate::ffi;
use crate::insn::{Insn, InsnP4, RawOpcode};
use crate::key_info::{Collation, KeyInfo};
use crate::value::Value;

// Re-export for backwards compatibility
#[doc(hidden)]
pub use crate::insn::RawOpcode as Opcode;

/// Address of an instruction in the VDBE program
///
/// Addresses are 0-based indices into the opcode array.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Address(pub i32);

impl Address {
    /// Get the raw address value
    #[inline]
    pub fn raw(&self) -> i32 {
        self.0
    }
}

impl std::fmt::Display for Address {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "@{}", self.0)
    }
}

/// Record of an instruction for display and inspection
///
/// This stores the information needed to display instructions in SQLite's
/// EXPLAIN format. Each record captures the opcode name, operands (P1-P5),
/// and an optional comment.
///
/// # Example
///
/// ```no_run
/// use sqlite_vdbe::{Connection, Insn};
///
/// let mut conn = Connection::open_in_memory()?;
/// let mut builder = conn.new_program()?;
///
/// let r1 = builder.alloc_register();
/// builder.add_with_comment(Insn::Integer { value: 42, dest: r1 }, "the answer");
/// builder.add(Insn::Halt);
///
/// let program = builder.finish(1)?;
///
/// // Access individual instruction records
/// for insn in program.instructions() {
///     println!("{}: p1={}, p2={}", insn.opcode, insn.p1, insn.p2);
/// }
/// # Ok::<(), sqlite_vdbe::Error>(())
/// ```
#[derive(Debug, Clone)]
pub struct InsnRecord {
    /// Opcode name (e.g., "Add", "Integer", "Goto")
    pub opcode: String,
    /// P1 operand
    pub p1: i32,
    /// P2 operand
    pub p2: i32,
    /// P3 operand
    pub p3: i32,
    /// P4 operand as string (empty if not used)
    pub p4: String,
    /// P5 operand
    pub p5: u16,
    /// Optional comment for display
    pub comment: String,
}

/// A VDBE program under construction
///
/// Use this to build a VDBE program by adding instructions one at a time.
/// When finished, call `finish()` to get an executable `Program`.
///
/// # Example
///
/// ```no_run
/// use sqlite_vdbe::{Connection, Insn};
///
/// let mut conn = Connection::open_in_memory()?;
/// let mut builder = conn.new_program()?;
///
/// // Allocate registers
/// let r1 = builder.alloc_register();
/// let r2 = builder.alloc_register();
/// let r3 = builder.alloc_register();
///
/// // Build program: compute 1 + 2
/// builder.add(Insn::Integer { value: 1, dest: r1 });
/// builder.add(Insn::Integer { value: 2, dest: r2 });
/// builder.add(Insn::Add { lhs: r1, rhs: r2, dest: r3 });
/// builder.add(Insn::ResultRow { start: r3, count: 1 });
/// builder.add(Insn::Halt);
///
/// // Finish and execute
/// let mut program = builder.finish(1)?;
///
/// # Ok::<(), sqlite_vdbe::Error>(())
/// ```
pub struct ProgramBuilder {
    raw: *mut ffi::Vdbe,
    db: *mut ffi::sqlite3,
    next_register: i32,
    next_cursor: i32,
    /// Recorded instructions for display purposes
    instructions: Vec<InsnRecord>,
    /// The address each entry of `instructions` was added at.
    record_addrs: Vec<i32>,
    /// The first P4 string `add_with_comment` couldn't pass to SQLite (it
    /// has a NUL byte, or allocation failed). `finish` returns it.
    deferred_error: Option<Error>,
    /// Cursors opened on an index (with a KeyInfo).
    index_cursors: std::collections::HashSet<i32>,
    /// How each cursor is opened by the `Insn`s added (see `check_cursors`).
    cursor_opens: std::collections::HashMap<i32, CursorOpen>,
    /// `OpenDup`s added: (new cursor, original cursor).
    cursor_dups: Vec<(i32, i32)>,
    /// The addresses of the open instructions above.
    tracked_open_addrs: std::collections::HashSet<i32>,
    /// `Column`s added: (cursor, column).
    column_reads: Vec<(i32, i32)>,
    /// The aggregate (lowercase name, argument count) each accumulator
    /// register belongs to.
    accumulators: std::collections::HashMap<i32, (String, i32)>,
    // Mark as !Send and !Sync
    _marker: PhantomData<*const ()>,
}

impl ProgramBuilder {
    /// Create a new program builder
    ///
    /// This is called internally by `Connection::new_program()`.
    pub(crate) fn new(db: *mut ffi::sqlite3) -> Result<Self> {
        let raw = unsafe { ffi::sqlite3_vdbe_create(db) };
        if raw.is_null() {
            return Err(Error::AllocationFailed);
        }

        Ok(ProgramBuilder {
            raw,
            db,
            next_register: 1, // Register 0 is reserved
            next_cursor: 0,
            instructions: Vec::new(),
            record_addrs: Vec::new(),
            deferred_error: None,
            index_cursors: std::collections::HashSet::new(),
            cursor_opens: std::collections::HashMap::new(),
            cursor_dups: Vec::new(),
            tracked_open_addrs: std::collections::HashSet::new(),
            column_reads: Vec::new(),
            accumulators: std::collections::HashMap::new(),
            _marker: PhantomData,
        })
    }

    /// Allocate a register and return its index
    ///
    /// Registers are 1-based (register 0 is reserved).
    pub fn alloc_register(&mut self) -> i32 {
        let reg = self.next_register;
        self.next_register += 1;
        reg
    }

    /// Allocate multiple consecutive registers
    ///
    /// Returns the index of the first register. The allocated registers
    /// are `first..first+count`.
    pub fn alloc_registers(&mut self, count: i32) -> i32 {
        let first = self.next_register;
        self.next_register += count;
        first
    }

    /// Allocate a cursor slot and return its index
    ///
    /// Cursors are 0-based.
    pub fn alloc_cursor(&mut self) -> i32 {
        let cursor = self.next_cursor;
        self.next_cursor += 1;
        cursor
    }

    /// Get the number of registers allocated so far
    pub fn register_count(&self) -> i32 {
        self.next_register
    }

    /// Get the number of cursors allocated so far
    pub fn cursor_count(&self) -> i32 {
        self.next_cursor
    }

    /// Add an instruction to the program
    ///
    /// This is the primary method for building VDBE programs. Each instruction
    /// variant contains all the operands needed for that specific opcode.
    ///
    /// Returns the address of the added instruction.
    ///
    /// # Example
    ///
    /// ```no_run
    /// use sqlite_vdbe::{Connection, Insn};
    ///
    /// let mut conn = Connection::open_in_memory()?;
    /// let mut builder = conn.new_program()?;
    ///
    /// let r1 = builder.alloc_register();
    /// let r2 = builder.alloc_register();
    /// let r3 = builder.alloc_register();
    ///
    /// builder.add(Insn::Integer { value: 10, dest: r1 });
    /// builder.add(Insn::Integer { value: 32, dest: r2 });
    /// builder.add(Insn::Add { lhs: r1, rhs: r2, dest: r3 });
    /// builder.add(Insn::ResultRow { start: r3, count: 1 });
    /// builder.add(Insn::Halt);
    ///
    /// # Ok::<(), sqlite_vdbe::Error>(())
    /// ```
    pub fn add(&mut self, insn: Insn) -> Address {
        self.add_with_comment(insn, "")
    }

    /// Add an instruction to the program with a comment
    ///
    /// Same as `add()`, but allows attaching a comment that will be displayed
    /// when the program is printed in EXPLAIN format.
    ///
    /// # Example
    ///
    /// ```no_run
    /// use sqlite_vdbe::{Connection, Insn};
    ///
    /// let mut conn = Connection::open_in_memory()?;
    /// let mut builder = conn.new_program()?;
    ///
    /// let r1 = builder.alloc_register();
    /// builder.add_with_comment(Insn::Integer { value: 42, dest: r1 }, "r[1]=42");
    ///
    /// # Ok::<(), sqlite_vdbe::Error>(())
    /// ```
    ///
    /// A P4 string must not contain a NUL byte, since SQLite reads it as a C
    /// string. The exception is `String8`, which is emitted as `String` (the
    /// byte length in P1) when its value has one, so it loads exactly. For
    /// any other instruction, the string is left out and [`finish`] returns
    /// [`Error::NulError`].
    ///
    /// [`finish`]: ProgramBuilder::finish
    pub fn add_with_comment(&mut self, insn: Insn, comment: &str) -> Address {
        if let Insn::Real { value, dest } = insn {
            if value.is_nan() {
                // SQLite has no NaN (sqlite3_bind_double gives NULL), and
                // OP_Real must not hold one.
                return self.add_with_comment(Insn::Null { dest, count: 0 }, comment);
            }
        }
        if let Some(reason) = insn.invalid() {
            // SQLite would read out of bounds. Keep the addresses right with
            // a Noop; `finish` reports the error.
            self.deferred_error.get_or_insert(Error::InvalidInsn {
                insn: insn.name(),
                reason,
            });
            return self.add_with_comment(Insn::Noop, comment);
        }
        if let Some(addr) = self.add_function_call(&insn, comment) {
            return addr;
        }
        if let Insn::OpenEphemeralIndex { cursor, .. } | Insn::OpenAutoindex { cursor, .. } = &insn
        {
            self.index_cursors.insert(*cursor);
        }
        self.track_cursors(&insn);
        let mut opcode = insn.raw_opcode() as i32;
        let (mut p1, p2, p3, p5) = insn.operands();
        let mut name = insn.name().to_string();
        if let Insn::String8 { value, .. } = &insn {
            if value.contains('\0') {
                opcode = RawOpcode::String as i32;
                p1 = value.len() as i32;
                name = "String".to_string();
            }
        }

        // Get P4 string representation for display
        let p4_str = match insn.p4() {
            Some(InsnP4::Int(i)) => i.to_string(),
            Some(InsnP4::String(ref s)) => s.clone(),
            Some(InsnP4::Bytes(ref b)) => {
                let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
                format!("x'{hex}'")
            }
            // As SQLite's EXPLAIN shows it: k(N,[-]COLL,...), BINARY blank.
            Some(InsnP4::KeyInfo(ref k)) => {
                let mut out = format!("k({}", k.fields.len());
                for f in &k.fields {
                    out.push(',');
                    if f.desc {
                        out.push('-');
                    }
                    if f.collation != Collation::Binary {
                        out.push_str(f.collation.name());
                    }
                }
                out.push(')');
                out
            }
            Some(InsnP4::EmptyIndex) | None => String::new(),
        };

        // Record instruction for display, with the address it is about to get
        self.record_addrs
            .push(unsafe { ffi::sqlite3VdbeCurrentAddr(self.raw) });
        self.instructions.push(InsnRecord {
            opcode: name,
            p1,
            p2,
            p3,
            p4: p4_str,
            p5,
            comment: comment.to_string(),
        });

        // Handle P4 if present
        if let Some(p4) = insn.p4() {
            let addr = match p4 {
                InsnP4::Int(i) => unsafe {
                    ffi::sqlite3VdbeAddOp4Int(self.raw, opcode, p1, p2, p3, i)
                },
                InsnP4::String(ref s) => {
                    let p4 = if opcode == RawOpcode::String as i32 {
                        // Its length is in P1, so the bytes may include NUL.
                        Ok(s.as_bytes())
                    } else {
                        CString::new(s.as_str())
                            .map(|_| s.as_bytes())
                            .map_err(Error::NulError)
                    };
                    self.add_op4_bytes(opcode, p1, p2, p3, p4)
                }
                // Its length is in P1, so the bytes may include NUL.
                InsnP4::Bytes(ref b) => self.add_op4_bytes(opcode, p1, p2, p3, Ok(b)),
                InsnP4::KeyInfo(ref k) => self.add_op4_key_info(opcode, p1, p2, p3, k),
                // IdxDelete reads the Index only when the key is missing, to
                // look for it once more before reporting SQLITE_CORRUPT_INDEX.
                // An Index with no columns skips the search (it is static and
                // never freed).
                InsnP4::EmptyIndex => unsafe {
                    ffi::sqlite3VdbeAddOp4(
                        self.raw,
                        opcode,
                        p1,
                        p2,
                        p3,
                        ffi::sqlite3_vdbe_empty_index(),
                        ffi::P4_INDEX,
                    )
                },
            };
            if p5 != 0 {
                unsafe { ffi::sqlite3VdbeChangeP5(self.raw, p5) };
            }
            return Address(addr);
        }

        // No P4, use appropriate add function
        let addr = if p3 != 0 {
            unsafe { ffi::sqlite3VdbeAddOp3(self.raw, opcode, p1, p2, p3) }
        } else if p2 != 0 || matches!(insn, Insn::Goto { .. } | Insn::Integer { value: 0, .. }) {
            unsafe { ffi::sqlite3VdbeAddOp2(self.raw, opcode, p1, p2) }
        } else if p1 != 0 {
            unsafe { ffi::sqlite3VdbeAddOp1(self.raw, opcode, p1) }
        } else {
            unsafe { ffi::sqlite3VdbeAddOp0(self.raw, opcode) }
        };

        if p5 != 0 {
            unsafe { ffi::sqlite3VdbeChangeP5(self.raw, p5) };
        }

        Address(addr)
    }

    // =========================================================================
    // Legacy API (kept for backwards compatibility)
    // =========================================================================

    /// Add an op whose P4 is a copy of `p4` (freed by SQLite). If `p4` is an
    /// error, or the copy fails, add the op without P4 to keep the addresses
    /// right; `finish` reports the error.
    fn add_op4_bytes(&mut self, opcode: i32, p1: i32, p2: i32, p3: i32, p4: Result<&[u8]>) -> i32 {
        match p4.and_then(sqlite_string) {
            Ok(ptr) => unsafe {
                ffi::sqlite3VdbeAddOp4(self.raw, opcode, p1, p2, p3, ptr, ffi::P4_DYNAMIC)
            },
            Err(e) => {
                self.deferred_error.get_or_insert(e);
                unsafe { ffi::sqlite3VdbeAddOp3(self.raw, opcode, p1, p2, p3) }
            }
        }
    }

    /// Add `insn` if it calls a SQL function (or is a `CollSeq`), with the
    /// FuncDef or context SQLite needs, and return its address. `None` for
    /// any other instruction. On failure, adds a Noop to keep the addresses
    /// right; `finish` reports the error.
    fn add_function_call(&mut self, insn: &Insn, comment: &str) -> Option<Address> {
        let (name, num_args, p1, p2, p3, accum) = match insn {
            Insn::Function {
                name,
                args,
                num_args,
                dest,
            }
            | Insn::PureFunc {
                name,
                args,
                num_args,
                dest,
            } => (name, *num_args, 0, *args, *dest, None),
            Insn::AggStep {
                name,
                args,
                num_args,
                accum,
            }
            | Insn::AggInverse {
                name,
                args,
                num_args,
                accum,
            } => (name, *num_args, 0, *args, *accum, Some(*accum)),
            Insn::AggFinal {
                name,
                num_args,
                accum,
            } => (name, *num_args, *accum, 0, 0, Some(*accum)),
            Insn::AggValue {
                name,
                num_args,
                accum,
                dest,
            } => (name, *num_args, *accum, 0, *dest, Some(*accum)),
            Insn::CollSeq { dest, collation } => {
                let before = unsafe { ffi::sqlite3VdbeCurrentAddr(self.raw) };
                let addr = unsafe {
                    ffi::sqlite3_vdbe_add_collseq(
                        self.raw,
                        *dest,
                        collation_name(*collation).as_ptr(),
                    )
                };
                if addr < 0 {
                    self.deferred_error.get_or_insert(Error::AllocationFailed);
                    return Some(self.add_with_comment(Insn::Noop, comment));
                }
                self.record(
                    before,
                    insn,
                    *dest,
                    0,
                    0,
                    collation.name().to_string(),
                    comment,
                );
                return Some(Address(addr));
            }
            _ => return None,
        };
        let fail = |this: &mut Self, reason: &'static str| {
            this.deferred_error.get_or_insert(Error::Function {
                name: name.clone(),
                num_args,
                reason,
            });
            Some(this.add_with_comment(Insn::Noop, comment))
        };
        if let Some(accum) = accum {
            let key = (name.to_lowercase(), num_args);
            match self.accumulators.get(&accum) {
                Some(owner) if *owner != key => {
                    return fail(self, "uses the accumulator register of another aggregate");
                }
                _ => {
                    self.accumulators.insert(accum, key);
                }
            }
        }
        let Ok(c_name) = CString::new(name.as_str()) else {
            return fail(self, "no such function");
        };
        let opcode = insn.raw_opcode() as i32;
        let addr = unsafe {
            ffi::sqlite3_vdbe_add_function(self.raw, opcode, p1, p2, p3, num_args, c_name.as_ptr())
        };
        if addr < 0 {
            return fail(
                self,
                match addr {
                    -1 => "no such function",
                    -2 => "is part of SQL syntax, not callable",
                    -3 => "is a window-only function",
                    -4 => "is an aggregate",
                    -5 => "is not an aggregate",
                    -6 => "has no inverse (not usable as a window function)",
                    -7 => "has no value function (not usable as a window function)",
                    _ => "could not be allocated",
                },
            );
        }
        // The call is the last op added (a CollSeq may precede it).
        let at = unsafe { ffi::sqlite3VdbeCurrentAddr(self.raw) } - 1;
        let (r1, r2, r3, _) = insn.operands();
        let p4 = format!("{}({num_args})", name.to_lowercase());
        self.record(at, insn, r1, r2, r3, p4, comment);
        Some(Address(addr))
    }

    /// Record `insn` at `addr` for the listing.
    #[allow(clippy::too_many_arguments)]
    fn record(
        &mut self,
        addr: i32,
        insn: &Insn,
        p1: i32,
        p2: i32,
        p3: i32,
        p4: String,
        comment: &str,
    ) {
        self.record_addrs.push(addr);
        self.instructions.push(InsnRecord {
            opcode: insn.name().to_string(),
            p1,
            p2,
            p3,
            p4,
            p5: 0,
            comment: comment.to_string(),
        });
    }

    /// Add an op whose P4 is a new SQLite KeyInfo built from `k`. If SQLite
    /// can't build it, add the op without P4 to keep the addresses right;
    /// `finish` reports the error.
    fn add_op4_key_info(&mut self, opcode: i32, p1: i32, p2: i32, p3: i32, k: &KeyInfo) -> i32 {
        let flags: Vec<u8> = k.fields.iter().map(|f| f.desc as u8).collect();
        let names: Vec<*const std::ffi::c_char> = k
            .fields
            .iter()
            .map(|f| collation_name(f.collation).as_ptr())
            .collect();
        let addr = unsafe {
            ffi::sqlite3_vdbe_add_op4_keyinfo(
                self.raw,
                opcode,
                p1,
                p2,
                p3,
                k.fields.len() as i32,
                k.extra as i32,
                flags.as_ptr(),
                names.as_ptr(),
            )
        };
        if addr >= 0 {
            return addr;
        }
        self.deferred_error.get_or_insert(Error::AllocationFailed);
        unsafe { ffi::sqlite3VdbeAddOp3(self.raw, opcode, p1, p2, p3) }
    }

    /// Add an opcode with no operands
    ///
    /// **Deprecated**: Use `add(Insn::...)` instead.
    ///
    /// Returns the address of the added instruction.
    pub fn add_op0(&mut self, op: Opcode) -> Address {
        let addr = unsafe { ffi::sqlite3VdbeAddOp0(self.raw, op as i32) };
        Address(addr)
    }

    /// Add an opcode with one operand (P1)
    ///
    /// Returns the address of the added instruction.
    pub fn add_op1(&mut self, op: Opcode, p1: i32) -> Address {
        let addr = unsafe { ffi::sqlite3VdbeAddOp1(self.raw, op as i32, p1) };
        Address(addr)
    }

    /// Add an opcode with two operands (P1, P2)
    ///
    /// Returns the address of the added instruction.
    pub fn add_op2(&mut self, op: Opcode, p1: i32, p2: i32) -> Address {
        let addr = unsafe { ffi::sqlite3VdbeAddOp2(self.raw, op as i32, p1, p2) };
        Address(addr)
    }

    /// Add an opcode with three operands (P1, P2, P3)
    ///
    /// Returns the address of the added instruction.
    pub fn add_op3(&mut self, op: Opcode, p1: i32, p2: i32, p3: i32) -> Address {
        let addr = unsafe { ffi::sqlite3VdbeAddOp3(self.raw, op as i32, p1, p2, p3) };
        Address(addr)
    }

    /// Add an opcode with P4 as a 32-bit integer
    ///
    /// Returns the address of the added instruction.
    pub fn add_op4_int(&mut self, op: Opcode, p1: i32, p2: i32, p3: i32, p4: i32) -> Address {
        let addr = unsafe { ffi::sqlite3VdbeAddOp4Int(self.raw, op as i32, p1, p2, p3, p4) };
        Address(addr)
    }

    /// Add an opcode with P4 as a string
    ///
    /// The string is copied into SQLite-managed memory.
    /// Returns the address of the added instruction.
    pub fn add_op4_str(
        &mut self,
        op: Opcode,
        p1: i32,
        p2: i32,
        p3: i32,
        p4: &str,
    ) -> Result<Address> {
        let c_str = CString::new(p4)?;
        // SQLite frees P4_DYNAMIC strings with sqlite3_free, so the copy must be
        // allocated with sqlite3_malloc (a Rust-owned CString would be freed
        // twice, by Rust and by SQLite).
        let bytes = c_str.as_bytes_with_nul();
        let addr = unsafe {
            let ptr = ffi::sqlite3_malloc(bytes.len() as i32);
            if ptr.is_null() {
                return Err(Error::AllocationFailed);
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr as *mut u8, bytes.len());
            ffi::sqlite3VdbeAddOp4(
                self.raw,
                op as i32,
                p1,
                p2,
                p3,
                ptr as *const i8,
                ffi::P4_DYNAMIC, // SQLite takes ownership and frees
            )
        };
        Ok(Address(addr))
    }

    /// Set the P5 flags on the last added instruction
    pub fn change_p5(&mut self, p5: u16) {
        unsafe {
            ffi::sqlite3VdbeChangeP5(self.raw, p5);
        }
    }

    /// Get the address of the next instruction to be added
    pub fn current_addr(&self) -> Address {
        let addr = unsafe { ffi::sqlite3VdbeCurrentAddr(self.raw) };
        Address(addr)
    }

    /// Make the instruction at `addr` jump to the current position
    ///
    /// This is useful for patching forward jumps after the target is known.
    pub fn jump_here(&mut self, addr: Address) {
        unsafe {
            ffi::sqlite3VdbeJumpHere(self.raw, addr.0);
        }
    }

    /// Create a label for forward jumps
    ///
    /// Labels are negative numbers that get resolved to actual addresses
    /// when `resolve_label()` is called.
    pub fn make_label(&mut self) -> i32 {
        unsafe { ffi::sqlite3_vdbe_make_label(self.raw) }
    }

    /// Resolve a label to the current address
    ///
    /// After this call, any instructions that jump to the label will
    /// jump to the current position.
    pub fn resolve_label(&mut self, label: i32) {
        unsafe {
            ffi::sqlite3_vdbe_resolve_label(self.raw, label);
        }
    }

    /// Get the number of opcodes currently in the program
    pub fn op_count(&self) -> i32 {
        unsafe { ffi::sqlite3_vdbe_op_count(self.raw) }
    }

    /// The operands of the op at `addr`: (opcode, p1, p2, p3, p5).
    fn op_at(&self, addr: i32) -> Option<(i32, i32, i32, i32, i32)> {
        let (mut opcode, mut p1, mut p2, mut p3, mut p5) = (0, 0, 0, 0, 0);
        let rc = unsafe {
            ffi::sqlite3_vdbe_op_operands(
                self.raw,
                addr,
                &mut opcode,
                &mut p1,
                &mut p2,
                &mut p3,
                &mut p5,
            )
        };
        (rc == ffi::SQLITE_OK).then_some((opcode, p1, p2, p3, p5))
    }

    /// Note how `insn` opens or reads a cursor, for `check_cursors`.
    fn track_cursors(&mut self, insn: &Insn) {
        let table = |columns: i32, ephemeral: bool| CursorOpen {
            columns: Some(columns),
            ephemeral,
        };
        let open = match insn {
            Insn::OpenRead {
                cursor,
                num_columns,
                ..
            }
            | Insn::OpenWrite {
                cursor,
                num_columns,
                ..
            }
            | Insn::OpenPseudo {
                cursor,
                num_columns,
                ..
            } => Some((*cursor, table(*num_columns, false))),
            Insn::OpenEphemeral {
                cursor,
                num_columns,
            } => Some((*cursor, table(*num_columns, true))),
            Insn::OpenReadIndex {
                cursor, key_info, ..
            }
            | Insn::OpenWriteIndex {
                cursor, key_info, ..
            }
            | Insn::ReopenIdx {
                cursor, key_info, ..
            } => Some((*cursor, table(key_info.num_columns(), false))),
            Insn::OpenEphemeralIndex { cursor, key_info }
            | Insn::OpenAutoindex { cursor, key_info } => {
                Some((*cursor, table(key_info.num_columns(), true)))
            }
            Insn::SorterOpen { cursor, .. } => Some((
                *cursor,
                CursorOpen {
                    columns: None,
                    ephemeral: false,
                },
            )),
            Insn::OpenDup {
                cursor,
                orig_cursor,
            } => {
                self.cursor_dups.push((*cursor, *orig_cursor));
                self.tracked_open_addrs
                    .insert(unsafe { ffi::sqlite3VdbeCurrentAddr(self.raw) });
                None
            }
            Insn::Column { cursor, column, .. } => {
                self.column_reads.push((*cursor, *column));
                None
            }
            _ => None,
        };
        if let Some((cursor, open)) = open {
            self.tracked_open_addrs
                .insert(unsafe { ffi::sqlite3VdbeCurrentAddr(self.raw) });
            let merged = match self.cursor_opens.remove(&cursor) {
                Some(prev) => prev.merge(open),
                None => open,
            };
            self.cursor_opens.insert(cursor, merged);
        }
    }

    /// SQLite trusts the cursor operands it is given:
    /// - `Column` on a cursor never opened dereferences NULL; past the
    ///   column count the cursor was opened with, it writes out of bounds;
    ///   on a sorter (no b-tree), it reads the sorter as one.
    /// - `OpenDup` copies the private b-tree of an ephemeral cursor; on any
    ///   other cursor there is none (NULL).
    ///
    /// Cursors also opened by ops the builder did not see (`Insn::Raw`, the
    /// `add_op*` methods) are not checked.
    fn check_cursors(&self) -> Result<()> {
        let n_ops = unsafe { ffi::sqlite3_vdbe_op_count(self.raw) };
        let opens = [
            RawOpcode::OpenRead,
            RawOpcode::OpenWrite,
            RawOpcode::OpenEphemeral,
            RawOpcode::OpenAutoindex,
            RawOpcode::OpenDup,
            RawOpcode::OpenPseudo,
            RawOpcode::SorterOpen,
            RawOpcode::ReopenIdx,
        ]
        .map(|o| o as i32);
        let untracked: std::collections::HashSet<i32> = (0..n_ops)
            .filter(|a| !self.tracked_open_addrs.contains(a))
            .filter_map(|a| self.op_at(a))
            .filter(|op| opens.contains(&op.0))
            .map(|op| op.1)
            .collect();
        let invalid = |insn, reason| Err(Error::InvalidInsn { insn, reason });

        let mut opened = self.cursor_opens.clone();
        for &(cursor, orig) in &self.cursor_dups {
            if untracked.contains(&orig) {
                continue;
            }
            match self.cursor_opens.get(&orig) {
                Some(o) if o.ephemeral => {
                    let merged = match opened.remove(&cursor) {
                        Some(prev) => prev.merge(*o),
                        None => *o,
                    };
                    opened.insert(cursor, merged);
                }
                _ => {
                    return invalid(
                        "OpenDup",
                        "duplicates a cursor not opened as an ephemeral table or index",
                    );
                }
            }
        }
        for &(cursor, column) in &self.column_reads {
            if untracked.contains(&cursor) {
                continue;
            }
            match opened.get(&cursor) {
                None => return invalid("Column", "reads from a cursor that is never opened"),
                Some(CursorOpen { columns: None, .. }) => {
                    return invalid(
                        "Column",
                        "reads from a sorter cursor (read SorterData through OpenPseudo)",
                    );
                }
                Some(CursorOpen {
                    columns: Some(n), ..
                }) if column < 0 || column >= *n => {
                    return invalid("Column", "reads past the columns its cursor is opened with");
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// SQLite reads the op after a `SeekScan` as its `SeekGE`, and compares
    /// with that cursor's KeyInfo. Check it is a `SeekGE` on an index cursor.
    fn check_seek_scans(&self) -> Result<()> {
        let n_ops = unsafe { ffi::sqlite3_vdbe_op_count(self.raw) };
        for addr in 0..n_ops {
            if self.op_at(addr).map(|o| o.0) != Some(RawOpcode::SeekScan as i32) {
                continue;
            }
            let ok = match self.op_at(addr + 1) {
                Some((op, cursor, ..)) => {
                    op == RawOpcode::SeekGE as i32 && self.index_cursors.contains(&cursor)
                }
                None => false,
            };
            if !ok {
                return Err(Error::InvalidInsn {
                    insn: "SeekScan",
                    reason: "must be followed by a SeekGE on an index cursor",
                });
            }
        }
        Ok(())
    }

    /// The highest parameter number any `Variable` reads, or 0. Scans
    /// SQLite's opcode array, so ops added with `add_op*` count too.
    fn max_variable_param(&self) -> i32 {
        let n_ops = unsafe { ffi::sqlite3_vdbe_op_count(self.raw) };
        (0..n_ops)
            .filter_map(|addr| self.op_at(addr))
            .filter(|op| op.0 == RawOpcode::Variable as i32)
            .map(|op| op.1)
            .max()
            .unwrap_or(0)
    }

    /// Finish building the program and prepare for execution
    ///
    /// # Arguments
    ///
    /// * `num_columns` - Number of result columns (for ResultRow opcode)
    ///
    /// # Returns
    ///
    /// An executable `Program` that can be stepped through.
    ///
    /// # Errors
    ///
    /// [`Error::Function`] if a function instruction names no SQL function
    /// callable that way (see [`Insn::Function`]),
    /// [`Error::InvalidInsn`] if an instruction is malformed (see
    /// [`Insn::invalid`]),
    /// [`Error::NulError`] if an instruction other than `String8` had a P4
    /// string with a NUL byte, or [`Error::AllocationFailed`] if a P4 string
    /// couldn't be copied (see [`add_with_comment`]).
    ///
    /// [`add_with_comment`]: ProgramBuilder::add_with_comment
    pub fn finish(mut self, num_columns: u16) -> Result<Program> {
        if let Some(e) = self.deferred_error.take() {
            return Err(e);
        }
        self.check_seek_scans()?;
        self.check_cursors()?;
        unsafe {
            // SQLite leaves registers undefined (MEM_Undefined), not NULL, until
            // they are written, and reading one reads garbage. Like SQLite's own
            // programs, start with a setup block at the end: the Init at
            // address 0 jumps to it, it sets every register to NULL, and it
            // jumps back to address 1. It runs on every execution, including
            // after reset.
            let last_register = self.next_register - 1;
            if last_register >= 1 {
                let setup = ffi::sqlite3VdbeCurrentAddr(self.raw);
                ffi::sqlite3VdbeAddOp3(self.raw, RawOpcode::Null as i32, 0, 1, last_register);
                ffi::sqlite3VdbeAddOp2(self.raw, RawOpcode::Goto as i32, 0, 1);
                ffi::sqlite3VdbeChangeP2(self.raw, 0, setup);
            }

            // Set the number of result columns
            ffi::sqlite3VdbeSetNumCols(self.raw, num_columns as i32);

            // Prepare the program for execution. SQLite sizes the parameter
            // array (what `bind` writes and `Variable` reads) from the highest
            // `Variable` P1, as its parser does from the highest `?N`.
            let num_params = self.max_variable_param();
            ffi::sqlite3_vdbe_make_ready(
                self.raw,
                self.next_register,
                self.next_cursor,
                num_params,
            );
        }

        // The listing is built from SQLite's own opcode array, which includes
        // the `Init` at address 0 that `sqlite3VdbeCreate` adds, ops added with
        // the legacy `add_op*` methods, resolved jump labels and later changes
        // such as `change_p5` or `jump_here`. P4 text and comments come from
        // the records `add_with_comment` kept, matched by address.
        let mut recorded: std::collections::HashMap<i32, InsnRecord> = self
            .record_addrs
            .drain(..)
            .zip(std::mem::take(&mut self.instructions))
            .collect();
        let n_ops = unsafe { ffi::sqlite3_vdbe_op_count(self.raw) };
        let mut instructions = Vec::with_capacity(n_ops.max(0) as usize);
        for addr in 0..n_ops {
            let (mut opcode, mut p1, mut p2, mut p3, mut p5) = (0, 0, 0, 0, 0);
            let rc = unsafe {
                ffi::sqlite3_vdbe_op_operands(
                    self.raw,
                    addr,
                    &mut opcode,
                    &mut p1,
                    &mut p2,
                    &mut p3,
                    &mut p5,
                )
            };
            if rc != ffi::SQLITE_OK {
                break;
            }
            let mut rec = recorded.remove(&addr).unwrap_or_else(|| InsnRecord {
                opcode: opcode_name(opcode),
                p1,
                p2,
                p3,
                p4: String::new(),
                p5: 0,
                comment: String::new(),
            });
            (rec.p1, rec.p2, rec.p3, rec.p5) = (p1, p2, p3, p5 as u16);
            instructions.push(rec);
        }

        // Transfer ownership to Program (don't drop the Vdbe here)
        let program = Program {
            raw: self.raw,
            db: self.db,
            done: false,
            instructions,
            _marker: PhantomData,
        };

        // Prevent the builder from finalizing the Vdbe
        std::mem::forget(self);

        Ok(program)
    }

    /// Get the raw Vdbe pointer (for advanced use)
    ///
    /// # Safety
    ///
    /// The returned pointer is valid as long as the builder is alive.
    pub unsafe fn raw_ptr(&self) -> *mut ffi::Vdbe {
        self.raw
    }
}

impl Drop for ProgramBuilder {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe {
                ffi::sqlite3_vdbe_release_parse(self.raw);
                // Finalize the Vdbe to clean up resources
                ffi::sqlite3_finalize(self.raw as *mut ffi::sqlite3_stmt);
            }
        }
    }
}

/// Result of a single step in program execution
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepResult {
    /// A row of data is available
    Row,
    /// Execution completed successfully
    Done,
}

/// A prepared VDBE program ready for execution
///
/// Execute the program by calling `step()` repeatedly until it returns
/// `StepResult::Done`. After each `Row` result, use the `column_*` methods
/// to retrieve values.
///
/// # Example
///
/// ```no_run
/// use sqlite_vdbe::{Connection, Insn, StepResult};
///
/// let mut conn = Connection::open_in_memory()?;
/// let mut builder = conn.new_program()?;
///
/// let r1 = builder.alloc_register();
/// builder.add(Insn::Integer { value: 42, dest: r1 });
/// builder.add(Insn::ResultRow { start: r1, count: 1 });
/// builder.add(Insn::Halt);
///
/// let mut program = builder.finish(1)?;
///
/// while let StepResult::Row = program.step()? {
///     let value = program.column_int(0);
///     println!("Got value: {}", value);
/// }
///
/// # Ok::<(), sqlite_vdbe::Error>(())
/// ```
pub struct Program {
    raw: *mut ffi::Vdbe,
    db: *mut ffi::sqlite3,
    done: bool,
    /// Recorded instructions for display purposes
    instructions: Vec<InsnRecord>,
    // Mark as !Send and !Sync
    _marker: PhantomData<*const ()>,
}

impl Program {
    /// Wrap a statement prepared from SQL text.
    pub(crate) fn from_prepared(raw: *mut ffi::Vdbe, db: *mut ffi::sqlite3) -> Program {
        Program {
            raw,
            db,
            done: false,
            instructions: Vec::new(),
            _marker: PhantomData,
        }
    }

    /// Execute one step of the program
    ///
    /// Returns `Row` if a result row is available (retrieve with `column_*`),
    /// or `Done` if execution completed.
    pub fn step(&mut self) -> Result<StepResult> {
        let rc = unsafe { ffi::sqlite3_step(self.raw as *mut ffi::sqlite3_stmt) };

        match rc {
            ffi::SQLITE_ROW => Ok(StepResult::Row),
            ffi::SQLITE_DONE => {
                self.done = true;
                Ok(StepResult::Done)
            }
            _ => {
                // Statements not prepared with SQLITE_PREPARE_SAVESQL (which
                // includes every program built with ProgramBuilder) only copy
                // the error code and message (e.g. from a Halt with P4) to the
                // connection on reset. Reset now so the real error is reported.
                let reset_rc = unsafe { ffi::sqlite3_reset(self.raw as *mut ffi::sqlite3_stmt) };
                let rc = if reset_rc != ffi::SQLITE_OK {
                    reset_rc
                } else {
                    rc
                };
                self.done = true;
                // Get error message from connection
                let msg = unsafe {
                    let err = ffi::sqlite3_errmsg(self.db);
                    if err.is_null() {
                        String::new()
                    } else {
                        std::ffi::CStr::from_ptr(err).to_string_lossy().into_owned()
                    }
                };
                Err(Error::from_code_with_message(rc, msg))
            }
        }
    }

    /// Check if execution has completed
    pub fn is_done(&self) -> bool {
        self.done
    }

    /// Get the number of columns in the result set
    pub fn column_count(&self) -> i32 {
        unsafe { ffi::sqlite3_column_count(self.raw as *mut ffi::sqlite3_stmt) }
    }

    /// Get the type of column at index
    ///
    /// Returns one of: SQLITE_INTEGER, SQLITE_FLOAT, SQLITE_TEXT, SQLITE_BLOB, SQLITE_NULL
    pub fn column_type(&self, idx: i32) -> i32 {
        unsafe { ffi::sqlite3_column_type(self.raw as *mut ffi::sqlite3_stmt, idx) }
    }

    /// Get column value as a 32-bit integer
    pub fn column_int(&self, idx: i32) -> i32 {
        unsafe { ffi::sqlite3_column_int(self.raw as *mut ffi::sqlite3_stmt, idx) }
    }

    /// Get column value as a 64-bit integer
    pub fn column_int64(&self, idx: i32) -> i64 {
        unsafe { ffi::sqlite3_column_int64(self.raw as *mut ffi::sqlite3_stmt, idx) }
    }

    /// Get column value as a double (64-bit float)
    pub fn column_double(&self, idx: i32) -> f64 {
        unsafe { ffi::sqlite3_column_double(self.raw as *mut ffi::sqlite3_stmt, idx) }
    }

    /// Get column value as text (UTF-8)
    ///
    /// Returns `None` if the column is NULL.
    pub fn column_text(&self, idx: i32) -> Option<&str> {
        unsafe {
            let ptr = ffi::sqlite3_column_text(self.raw as *mut ffi::sqlite3_stmt, idx);
            if ptr.is_null() {
                return None;
            }
            let bytes = ffi::sqlite3_column_bytes(self.raw as *mut ffi::sqlite3_stmt, idx);
            let slice = std::slice::from_raw_parts(ptr, bytes as usize);
            std::str::from_utf8(slice).ok()
        }
    }

    /// Get column value as a blob (binary data)
    ///
    /// Returns `None` if the column is NULL. A zero-length value (an empty
    /// blob or empty text) is `Some(&[])`.
    pub fn column_blob(&self, idx: i32) -> Option<&[u8]> {
        unsafe {
            let ptr = ffi::sqlite3_column_blob(self.raw as *mut ffi::sqlite3_stmt, idx);
            if ptr.is_null() {
                // sqlite3_column_blob returns a NULL pointer for a zero-length
                // value too, so only the column type says whether it is NULL.
                return if self.column_type(idx) == ffi::SQLITE_NULL {
                    None
                } else {
                    Some(&[])
                };
            }
            let bytes = ffi::sqlite3_column_bytes(self.raw as *mut ffi::sqlite3_stmt, idx);
            Some(std::slice::from_raw_parts(ptr as *const u8, bytes as usize))
        }
    }

    /// Get column value as a `Value`
    ///
    /// Automatically determines the type and returns the appropriate variant.
    pub fn column_value(&self, idx: i32) -> Value {
        let col_type = self.column_type(idx);
        match col_type {
            ffi::SQLITE_INTEGER => Value::Integer(self.column_int64(idx)),
            ffi::SQLITE_FLOAT => Value::Real(self.column_double(idx)),
            ffi::SQLITE_TEXT => self
                .column_text(idx)
                .map(|s| Value::Text(s.to_string()))
                .unwrap_or(Value::Null),
            ffi::SQLITE_BLOB => self
                .column_blob(idx)
                .map(|b| Value::Blob(b.to_vec()))
                .unwrap_or(Value::Null),
            ffi::SQLITE_NULL => Value::Null,
            _ => Value::Null,
        }
    }

    /// Reset the program for re-execution
    ///
    /// After reset, the program can be stepped through again from the beginning.
    pub fn reset(&mut self) {
        unsafe {
            ffi::sqlite3_reset(self.raw as *mut ffi::sqlite3_stmt);
        }
        self.done = false;
    }

    /// Bind a value to the 1-based SQL parameter `idx` (`?1`, `?2`, ...)
    ///
    /// In a built program, parameter `idx` is what `Insn::Variable { param:
    /// idx, .. }` reads, and the program has as many parameters as the
    /// highest such `param`; binding past that returns SQLITE_RANGE. A
    /// parameter never bound reads NULL, and bindings are kept across
    /// [`reset`](Program::reset).
    pub fn bind(&mut self, idx: i32, value: &Value) -> Result<()> {
        let stmt = self.raw as *mut ffi::sqlite3_stmt;
        let rc = unsafe {
            match value {
                Value::Null => ffi::sqlite3_bind_null(stmt, idx),
                Value::Integer(i) => ffi::sqlite3_bind_int64(stmt, idx, *i),
                Value::Real(r) => ffi::sqlite3_bind_double(stmt, idx, *r),
                Value::Text(t) => ffi::sqlite3_bind_text(
                    stmt,
                    idx,
                    t.as_ptr() as *const i8,
                    t.len() as i32,
                    ffi::SQLITE_TRANSIENT,
                ),
                Value::Blob(b) => ffi::sqlite3_bind_blob(
                    stmt,
                    idx,
                    b.as_ptr() as *const std::ffi::c_void,
                    b.len() as i32,
                    ffi::SQLITE_TRANSIENT,
                ),
            }
        };
        if rc == ffi::SQLITE_OK {
            Ok(())
        } else {
            Err(Error::from_code(rc))
        }
    }

    /// Clear all bound parameters
    pub fn clear_bindings(&mut self) {
        unsafe {
            ffi::sqlite3_clear_bindings(self.raw as *mut ffi::sqlite3_stmt);
        }
    }

    /// Get the current VDBE state
    ///
    /// Returns one of: VDBE_INIT_STATE, VDBE_READY_STATE, VDBE_RUN_STATE, VDBE_HALT_STATE
    pub fn state(&self) -> i32 {
        unsafe { ffi::sqlite3_vdbe_state(self.raw) }
    }

    /// Get the number of registers in the program
    pub fn register_count(&self) -> i32 {
        unsafe { ffi::sqlite3_vdbe_mem_count(self.raw) }
    }

    /// Set a register value to an integer
    ///
    /// Note: This is for advanced use and should be called carefully.
    pub fn set_register_int(&mut self, reg: i32, value: i64) -> Result<()> {
        let rc = unsafe { ffi::sqlite3_vdbe_set_int(self.raw, reg, value) };
        if rc == ffi::SQLITE_OK {
            Ok(())
        } else {
            Err(Error::RegisterOutOfBounds {
                index: reg,
                max: self.register_count(),
            })
        }
    }

    /// Get an integer value from a register
    ///
    /// Note: This is for advanced use.
    pub fn get_register_int(&self, reg: i32) -> i64 {
        unsafe { ffi::sqlite3_vdbe_get_int(self.raw, reg) }
    }

    /// Set a register value to a double
    pub fn set_register_double(&mut self, reg: i32, value: f64) -> Result<()> {
        let rc = unsafe { ffi::sqlite3_vdbe_set_double(self.raw, reg, value) };
        if rc == ffi::SQLITE_OK {
            Ok(())
        } else {
            Err(Error::RegisterOutOfBounds {
                index: reg,
                max: self.register_count(),
            })
        }
    }

    /// Get a double value from a register
    pub fn get_register_double(&self, reg: i32) -> f64 {
        unsafe { ffi::sqlite3_vdbe_get_double(self.raw, reg) }
    }

    /// Set a register to NULL
    pub fn set_register_null(&mut self, reg: i32) -> Result<()> {
        let rc = unsafe { ffi::sqlite3_vdbe_set_null(self.raw, reg) };
        if rc == ffi::SQLITE_OK {
            Ok(())
        } else {
            Err(Error::RegisterOutOfBounds {
                index: reg,
                max: self.register_count(),
            })
        }
    }

    /// Check if a register value is NULL
    pub fn is_register_null(&self, reg: i32) -> bool {
        unsafe { ffi::sqlite3_vdbe_is_null(self.raw, reg) != 0 }
    }

    /// Get the raw Vdbe pointer (for advanced use)
    ///
    /// # Safety
    ///
    /// The returned pointer is valid as long as the Program is alive.
    pub unsafe fn raw_ptr(&self) -> *mut ffi::Vdbe {
        self.raw
    }

    /// Get the program's instructions, indexed by address
    ///
    /// This is the whole program as SQLite will run it: address 0 is the
    /// `Init` every program starts with, then everything that was added.
    /// Operands are read back after `finish`, so jump labels show as resolved
    /// addresses. P4 text and comments are those given to `add_with_comment`.
    pub fn instructions(&self) -> &[InsnRecord] {
        &self.instructions
    }
}

impl fmt::Display for Program {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Header
        writeln!(
            f,
            "{:<6}{:<15}{:<6}{:<6}{:<6}{:<15}{:<4}comment",
            "addr", "opcode", "p1", "p2", "p3", "p4", "p5"
        )?;
        writeln!(
            f,
            "{:<6}{:<15}{:<6}{:<6}{:<6}{:<15}{:<4}-------------",
            "----", "-------------", "----", "----", "----", "-------------", "--"
        )?;

        // Instructions
        for (addr, insn) in self.instructions.iter().enumerate() {
            writeln!(
                f,
                "{:<6}{:<15}{:<6}{:<6}{:<6}{:<15}{:<4}{}",
                addr, insn.opcode, insn.p1, insn.p2, insn.p3, insn.p4, insn.p5, insn.comment
            )?;
        }

        Ok(())
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe {
                ffi::sqlite3_finalize(self.raw as *mut ffi::sqlite3_stmt);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_address_display() {
        let addr = Address(42);
        assert_eq!(format!("{}", addr), "@42");
    }
}

/// The name SQLite uses for an opcode number (as shown by `EXPLAIN`).
fn opcode_name(opcode: i32) -> String {
    let name = unsafe { ffi::sqlite3OpcodeName(opcode) };
    if name.is_null() {
        return format!("Op{opcode}");
    }
    unsafe { std::ffi::CStr::from_ptr(name) }
        .to_string_lossy()
        .into_owned()
}

/// How the `Insn`s added open one cursor (merged over every open of it).
#[derive(Clone, Copy, Debug)]
struct CursorOpen {
    /// The most columns any open gives it; `None` if only a sorter.
    columns: Option<i32>,
    /// Every open is of an ephemeral table or index (so `OpenDup` works).
    ephemeral: bool,
}

impl CursorOpen {
    fn merge(self, other: CursorOpen) -> CursorOpen {
        CursorOpen {
            columns: match (self.columns, other.columns) {
                (Some(a), Some(b)) => Some(a.max(b)),
                (a, b) => a.or(b),
            },
            ephemeral: self.ephemeral && other.ephemeral,
        }
    }
}

/// The collating sequence's name as a C string.
fn collation_name(c: Collation) -> &'static std::ffi::CStr {
    match c {
        Collation::Binary => c"BINARY",
        Collation::NoCase => c"NOCASE",
        Collation::RTrim => c"RTRIM",
    }
}

/// Copy `bytes` into `sqlite3_malloc` memory with a 0 byte after them, for a
/// `P4_DYNAMIC` string (SQLite frees it with `sqlite3_free`).
fn sqlite_string(bytes: &[u8]) -> Result<*const std::ffi::c_char> {
    unsafe {
        let ptr = ffi::sqlite3_malloc((bytes.len() + 1) as i32) as *mut u8;
        if ptr.is_null() {
            return Err(Error::AllocationFailed);
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
        *ptr.add(bytes.len()) = 0;
        Ok(ptr as *const std::ffi::c_char)
    }
}
