//! VDBE Instructions with semantically named fields
//!
//! This module provides a high-level, ergonomic API for building VDBE programs.
//! Each instruction variant contains named fields that correspond to the
//! SQLite VDBE operands (P1, P2, P3, P4, P5).
//!
//! # Example
//!
//! ```no_run
//! use sqlite_vdbe::{Connection, Insn};
//!
//! let mut conn = Connection::open_in_memory()?;
//! let mut builder = conn.new_program()?;
//!
//! let r1 = builder.alloc_register();
//! let r2 = builder.alloc_register();
//! let r3 = builder.alloc_register();
//!
//! // Load constants
//! builder.add(Insn::Integer { value: 10, dest: r1 });
//! builder.add(Insn::Integer { value: 32, dest: r2 });
//!
//! // Add them
//! builder.add(Insn::Add { lhs: r1, rhs: r2, dest: r3 });
//!
//! // Output result
//! builder.add(Insn::ResultRow { start: r3, count: 1 });
//! builder.add(Insn::Halt);
//!
//! # Ok::<(), sqlite_vdbe::Error>(())
//! ```

use crate::handles::{Cursor, Label, Reg};
use crate::key_info::{Collation, KeyInfo};

/// Raw opcode values from SQLite's opcodes.h
///
/// These are the numeric values that map to SQLite's internal opcodes.
/// They must match the SQLite version being linked against (3.55.0).
/// A test (`src/constants_tests.rs`) checks every value against the bundled SQLite.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(non_camel_case_types)]
#[non_exhaustive]
pub enum RawOpcode {
    /// `OP_Savepoint` (0)
    Savepoint = 0,
    /// `OP_AutoCommit` (1)
    AutoCommit = 1,
    /// `OP_Transaction` (2)
    Transaction = 2,
    /// `OP_Checkpoint` (3)
    Checkpoint = 3,
    /// `OP_JournalMode` (4)
    JournalMode = 4,
    /// `OP_Vacuum` (5)
    Vacuum = 5,
    /// `OP_VFilter` (6)
    VFilter = 6,
    /// `OP_VUpdate` (7)
    VUpdate = 7,
    /// `OP_Init` (8)
    Init = 8,
    /// `OP_Goto` (9)
    Goto = 9,
    /// `OP_Gosub` (10)
    Gosub = 10,
    /// `OP_InitCoroutine` (11)
    InitCoroutine = 11,
    /// `OP_Yield` (12)
    Yield = 12,
    /// `OP_MustBeInt` (13)
    MustBeInt = 13,
    /// `OP_Jump` (14)
    Jump = 14,
    /// `OP_Once` (15)
    Once = 15,
    /// `OP_If` (16)
    If = 16,
    /// `OP_IfNot` (17)
    IfNot = 17,
    /// `OP_IsType` (18)
    IsType = 18,
    /// `OP_Not` (19)
    Not = 19,
    /// `OP_IfNullRow` (20)
    IfNullRow = 20,
    /// `OP_SeekLT` (21)
    SeekLT = 21,
    /// `OP_SeekLE` (22)
    SeekLE = 22,
    /// `OP_SeekGE` (23)
    SeekGE = 23,
    /// `OP_SeekGT` (24)
    SeekGT = 24,
    /// `OP_IfNoHope` (25)
    IfNoHope = 25,
    /// `OP_NoConflict` (26)
    NoConflict = 26,
    /// `OP_NotFound` (27)
    NotFound = 27,
    /// `OP_Found` (28)
    Found = 28,
    /// `OP_SeekRowid` (29)
    SeekRowid = 29,
    /// `OP_NotExists` (30)
    NotExists = 30,
    /// `OP_Last` (31)
    Last = 31,
    /// `OP_IfSizeBetween` (32)
    IfSizeBetween = 32,
    /// `OP_SorterSort` (33)
    SorterSort = 33,
    /// `OP_Sort` (34)
    Sort = 34,
    /// `OP_Rewind` (35)
    Rewind = 35,
    /// `OP_IfEmpty` (36)
    IfEmpty = 36,
    /// `OP_SorterNext` (37)
    SorterNext = 37,
    /// `OP_Prev` (38)
    Prev = 38,
    /// `OP_Next` (39)
    Next = 39,
    /// `OP_IdxLE` (40)
    IdxLE = 40,
    /// `OP_IdxGT` (41)
    IdxGT = 41,
    /// `OP_IdxLT` (42)
    IdxLT = 42,
    /// `OP_Or` (43)
    Or = 43,
    /// `OP_And` (44)
    And = 44,
    /// `OP_IdxGE` (45)
    IdxGE = 45,
    /// `OP_IFindKey` (46)
    IFindKey = 46,
    /// `OP_RowSetRead` (47)
    RowSetRead = 47,
    /// `OP_RowSetTest` (48)
    RowSetTest = 48,
    /// `OP_Program` (49)
    Program = 49,
    /// `OP_FkIfZero` (50)
    FkIfZero = 50,
    /// `OP_IsNull` (51)
    IsNull = 51,
    /// `OP_NotNull` (52)
    NotNull = 52,
    /// `OP_Ne` (53)
    Ne = 53,
    /// `OP_Eq` (54)
    Eq = 54,
    /// `OP_Gt` (55)
    Gt = 55,
    /// `OP_Le` (56)
    Le = 56,
    /// `OP_Lt` (57)
    Lt = 57,
    /// `OP_Ge` (58)
    Ge = 58,
    /// `OP_ElseEq` (59)
    ElseEq = 59,
    /// `OP_IfPos` (60)
    IfPos = 60,
    /// `OP_IfNotZero` (61)
    IfNotZero = 61,
    /// `OP_DecrJumpZero` (62)
    DecrJumpZero = 62,
    /// `OP_IncrVacuum` (63)
    IncrVacuum = 63,
    /// `OP_VNext` (64)
    VNext = 64,
    /// `OP_Filter` (65)
    Filter = 65,
    /// `OP_PureFunc` (66)
    PureFunc = 66,
    /// `OP_Function` (67)
    Function = 67,
    /// `OP_Return` (68)
    Return = 68,
    /// `OP_EndCoroutine` (69)
    EndCoroutine = 69,
    /// `OP_HaltIfNull` (70)
    HaltIfNull = 70,
    /// `OP_Halt` (71)
    Halt = 71,
    /// `OP_Integer` (72)
    Integer = 72,
    /// `OP_Int64` (73)
    Int64 = 73,
    /// `OP_String` (74)
    String = 74,
    /// `OP_BeginSubrtn` (75)
    BeginSubrtn = 75,
    /// `OP_Null` (76)
    Null = 76,
    /// `OP_SoftNull` (77)
    SoftNull = 77,
    /// `OP_Blob` (78)
    Blob = 78,
    /// `OP_Variable` (79)
    Variable = 79,
    /// `OP_Move` (80)
    Move = 80,
    /// `OP_Copy` (81)
    Copy = 81,
    /// `OP_SCopy` (82)
    SCopy = 82,
    /// `OP_IntCopy` (83)
    IntCopy = 83,
    /// `OP_FkCheck` (84)
    FkCheck = 84,
    /// `OP_ResultRow` (85)
    ResultRow = 85,
    /// `OP_CollSeq` (86)
    CollSeq = 86,
    /// `OP_AddImm` (87)
    AddImm = 87,
    /// `OP_RealAffinity` (88)
    RealAffinity = 88,
    /// `OP_Cast` (89)
    Cast = 89,
    /// `OP_Permutation` (90)
    Permutation = 90,
    /// `OP_Compare` (91)
    Compare = 91,
    /// `OP_IsTrue` (92)
    IsTrue = 92,
    /// `OP_ZeroOrNull` (93)
    ZeroOrNull = 93,
    /// `OP_Offset` (94)
    Offset = 94,
    /// `OP_Column` (95)
    Column = 95,
    /// `OP_TypeCheck` (96)
    TypeCheck = 96,
    /// `OP_Affinity` (97)
    Affinity = 97,
    /// `OP_MakeRecord` (98)
    MakeRecord = 98,
    /// `OP_Count` (99)
    Count = 99,
    /// `OP_ReadCookie` (100)
    ReadCookie = 100,
    /// `OP_SetCookie` (101)
    SetCookie = 101,
    /// `OP_ReopenIdx` (102)
    ReopenIdx = 102,
    /// `OP_BitAnd` (103)
    BitAnd = 103,
    /// `OP_BitOr` (104)
    BitOr = 104,
    /// `OP_ShiftLeft` (105)
    ShiftLeft = 105,
    /// `OP_ShiftRight` (106)
    ShiftRight = 106,
    /// `OP_Add` (107)
    Add = 107,
    /// `OP_Subtract` (108)
    Subtract = 108,
    /// `OP_Multiply` (109)
    Multiply = 109,
    /// `OP_Divide` (110)
    Divide = 110,
    /// `OP_Remainder` (111)
    Remainder = 111,
    /// `OP_Concat` (112)
    Concat = 112,
    /// `OP_OpenRead` (113)
    OpenRead = 113,
    /// `OP_OpenWrite` (114)
    OpenWrite = 114,
    /// `OP_BitNot` (115)
    BitNot = 115,
    /// `OP_OpenDup` (116)
    OpenDup = 116,
    /// `OP_OpenAutoindex` (117)
    OpenAutoindex = 117,
    /// `OP_String8` (118)
    String8 = 118,
    /// `OP_OpenEphemeral` (119)
    OpenEphemeral = 119,
    /// `OP_SorterOpen` (120)
    SorterOpen = 120,
    /// `OP_SequenceTest` (121)
    SequenceTest = 121,
    /// `OP_OpenPseudo` (122)
    OpenPseudo = 122,
    /// `OP_Close` (123)
    Close = 123,
    /// `OP_ColumnsUsed` (124)
    ColumnsUsed = 124,
    /// `OP_SeekScan` (125)
    SeekScan = 125,
    /// `OP_SeekHit` (126)
    SeekHit = 126,
    /// `OP_Sequence` (127)
    Sequence = 127,
    /// `OP_NewRowid` (128)
    NewRowid = 128,
    /// `OP_Insert` (129)
    Insert = 129,
    /// `OP_RowCell` (130)
    RowCell = 130,
    /// `OP_Delete` (131)
    Delete = 131,
    /// `OP_ResetCount` (132)
    ResetCount = 132,
    /// `OP_SorterCompare` (133)
    SorterCompare = 133,
    /// `OP_SorterData` (134)
    SorterData = 134,
    /// `OP_RowData` (135)
    RowData = 135,
    /// `OP_Rowid` (136)
    Rowid = 136,
    /// `OP_Stale` (137)
    Stale = 137,
    /// `OP_NullRow` (138)
    NullRow = 138,
    /// `OP_SeekEnd` (139)
    SeekEnd = 139,
    /// `OP_IdxInsert` (140)
    IdxInsert = 140,
    /// `OP_SorterInsert` (141)
    SorterInsert = 141,
    /// `OP_IdxDelete` (142)
    IdxDelete = 142,
    /// `OP_DeferredSeek` (143)
    DeferredSeek = 143,
    /// `OP_IdxRowid` (144)
    IdxRowid = 144,
    /// `OP_FinishSeek` (145)
    FinishSeek = 145,
    /// `OP_Destroy` (146)
    Destroy = 146,
    /// `OP_DbLock` (147)
    DbLock = 147,
    /// `OP_NoWriter` (148)
    NoWriter = 148,
    /// `OP_Clear` (149)
    Clear = 149,
    /// `OP_ResetSorter` (150)
    ResetSorter = 150,
    /// `OP_CreateBtree` (151)
    CreateBtree = 151,
    /// `OP_SqlExec` (152)
    SqlExec = 152,
    /// `OP_ParseSchema` (153)
    ParseSchema = 153,
    /// `OP_Real` (154)
    Real = 154,
    /// `OP_LoadAnalysis` (155)
    LoadAnalysis = 155,
    /// `OP_DropTable` (156)
    DropTable = 156,
    /// `OP_DropIndex` (157)
    DropIndex = 157,
    /// `OP_DropTrigger` (158)
    DropTrigger = 158,
    /// `OP_IntegrityCk` (159)
    IntegrityCk = 159,
    /// `OP_RowSetAdd` (160)
    RowSetAdd = 160,
    /// `OP_Param` (161)
    Param = 161,
    /// `OP_FkCounter` (162)
    FkCounter = 162,
    /// `OP_MemMax` (163)
    MemMax = 163,
    /// `OP_OffsetLimit` (164)
    OffsetLimit = 164,
    /// `OP_AggInverse` (165)
    AggInverse = 165,
    /// `OP_AggStep` (166)
    AggStep = 166,
    /// `OP_AggStep1` (167)
    AggStep1 = 167,
    /// `OP_AggValue` (168)
    AggValue = 168,
    /// `OP_AggFinal` (169)
    AggFinal = 169,
    /// `OP_Expire` (170)
    Expire = 170,
    /// `OP_CursorLock` (171)
    CursorLock = 171,
    /// `OP_CursorUnlock` (172)
    CursorUnlock = 172,
    /// `OP_TableLock` (173)
    TableLock = 173,
    /// `OP_VBegin` (174)
    VBegin = 174,
    /// `OP_VCreate` (175)
    VCreate = 175,
    /// `OP_VDestroy` (176)
    VDestroy = 176,
    /// `OP_VOpen` (177)
    VOpen = 177,
    /// `OP_VCheck` (178)
    VCheck = 178,
    /// `OP_VInitIn` (179)
    VInitIn = 179,
    /// `OP_VColumn` (180)
    VColumn = 180,
    /// `OP_VRename` (181)
    VRename = 181,
    /// `OP_Pagecount` (182)
    Pagecount = 182,
    /// `OP_MaxPgcnt` (183)
    MaxPgcnt = 183,
    /// `OP_ClrSubtype` (184)
    ClrSubtype = 184,
    /// `OP_GetSubtype` (185)
    GetSubtype = 185,
    /// `OP_SetSubtype` (186)
    SetSubtype = 186,
    /// `OP_FilterAdd` (187)
    FilterAdd = 187,
    /// `OP_Trace` (188)
    Trace = 188,
    /// `OP_CursorHint` (189)
    CursorHint = 189,
    /// `OP_ReleaseReg` (190)
    ReleaseReg = 190,
    /// `OP_Noop` (191)
    Noop = 191,
    /// `OP_Explain` (192)
    Explain = 192,
    /// `OP_Abortable` (193)
    Abortable = 193,
}

/// P4 parameter type for instructions that need it
#[derive(Debug, Clone)]
pub enum P4 {
    /// No P4 value
    None,
    /// Integer value
    Int(i32),
    /// String value (will be copied)
    String(String),
}

/// A type affinity (`SQLITE_AFF_*`), as used by comparisons and `Cast`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
#[non_exhaustive]
pub enum Affinity {
    /// `SQLITE_AFF_NONE`: no affinity.
    None = 0x40,
    /// `SQLITE_AFF_BLOB`: values are used as they are.
    Blob = 0x41,
    /// `SQLITE_AFF_TEXT`
    Text = 0x42,
    /// `SQLITE_AFF_NUMERIC`
    Numeric = 0x43,
    /// `SQLITE_AFF_INTEGER`
    Integer = 0x44,
    /// `SQLITE_AFF_REAL`
    Real = 0x45,
    /// `SQLITE_AFF_FLEXNUM`
    FlexNum = 0x46,
}

impl Affinity {
    /// The affinity character SQLite uses (`'A'` for BLOB, `'C'` for NUMERIC, ...).
    pub const fn code(self) -> u8 {
        self as u8
    }
}

/// The P5 flags of the comparison opcodes (`Eq`, `Ne`, `Lt`, `Le`, `Gt`, `Ge`).
///
/// The default is no affinity, no `JUMPIFNULL` and no `NULLEQ`: values are
/// compared as they are, and the jump is not taken if either operand is NULL.
///
/// ```
/// use sqlite_vdbe::{Affinity, CmpFlags};
///
/// // Like SQL's `a < b` on two numeric columns: text that looks like a number
/// // is compared as a number, and a NULL operand takes the jump.
/// let flags = CmpFlags::new().with_affinity(Affinity::Numeric).jump_if_null();
/// assert_eq!(flags.p5(), 0x43 | 0x10);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct CmpFlags {
    /// Coerce both operands to this affinity before comparing them.
    ///
    /// - `Numeric`, `Integer`, `Real`, `FlexNum`: an operand that is text (and
    ///   not also a number) is converted to a number if it looks like one.
    /// - `Text`: if either operand is text, a numeric operand is converted to text.
    /// - `None`, `Blob`, or no affinity: no conversion.
    ///
    /// The conversion only applies to the comparison: the operand registers
    /// keep their values and types.
    pub affinity: Option<Affinity>,
    /// `SQLITE_JUMPIFNULL`: take the jump if either operand is NULL. Without
    /// it, a NULL operand falls through. Ignored when `null_eq` is set.
    pub jump_if_null: bool,
    /// `SQLITE_NULLEQ`: NULL compares equal to NULL and unequal to everything
    /// else, so the result is never NULL. Only valid on `Eq` and `Ne`.
    pub null_eq: bool,
}

impl CmpFlags {
    /// `SQLITE_JUMPIFNULL`
    pub const JUMPIFNULL: u16 = 0x10;
    /// `SQLITE_NULLEQ`
    pub const NULLEQ: u16 = 0x80;

    /// No affinity and no flags (the same as `CmpFlags::default()`).
    pub const fn new() -> CmpFlags {
        CmpFlags {
            affinity: None,
            jump_if_null: false,
            null_eq: false,
        }
    }

    /// Set the affinity both operands are coerced to.
    pub const fn with_affinity(mut self, affinity: Affinity) -> CmpFlags {
        self.affinity = Some(affinity);
        self
    }

    /// Set `SQLITE_JUMPIFNULL`.
    pub const fn jump_if_null(mut self) -> CmpFlags {
        self.jump_if_null = true;
        self
    }

    /// Set `SQLITE_NULLEQ` (only valid on `Eq` and `Ne`).
    pub const fn null_eq(mut self) -> CmpFlags {
        self.null_eq = true;
        self
    }

    /// The P5 value these flags encode to.
    pub const fn p5(self) -> u16 {
        let mut p5 = match self.affinity {
            Some(a) => a as u16,
            None => 0,
        };
        if self.jump_if_null {
            p5 |= Self::JUMPIFNULL;
        }
        if self.null_eq {
            p5 |= Self::NULLEQ;
        }
        p5
    }
}

/// A VDBE instruction with semantically named fields
///
/// Each variant represents a specific VDBE opcode with its operands
/// named according to their semantic meaning.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum Insn {
    // =========================================================================
    // Constants - Load values into registers
    // =========================================================================
    /// The 32-bit integer value P1 is written into register P2.
    Integer {
        /// The integer value to store
        value: i32,
        /// Destination register
        dest: Reg,
    },

    /// Write a 64-bit integer into register P2.
    ///
    /// The value is split across P1 (the low 32 bits) and P3 (the high 32
    /// bits), as SQLite's `sqlite3VdbeAddInt64` does.
    Int64 {
        /// The integer value to store (in P1 and P3)
        value: i64,
        /// Destination register
        dest: Reg,
    },

    /// Write a 64-bit floating-point value into register P2.
    ///
    /// The value's bits are split across P1 (the low 32 bits) and P3 (the
    /// high 32 bits), as SQLite's `sqlite3VdbeAddDouble` does.
    ///
    /// SQLite has no NaN: binding or storing one gives NULL, and `Real`
    /// must never hold one. A NaN `value` is emitted as `Null` instead.
    Real {
        /// The floating-point value to store (in P1 and P3)
        value: f64,
        /// Destination register
        dest: Reg,
    },

    /// P4 points to a nul terminated UTF-8 string. This opcode is transformed
    /// into a String opcode before it is executed for the first time. During
    /// this transformation, the length of string P4 is computed and stored as
    /// the P1 parameter.
    String8 {
        /// The string value to store (in P4)
        value: String,
        /// Destination register
        dest: Reg,
    },

    /// Write a NULL into registers P2. If P3 greater than P2, then also write
    /// NULL into register P3 and every register in between P2 and P3. If P3 is
    /// less than P2 (typically P3 is zero) then only register P2 is set to
    /// NULL.
    ///
    /// If the P1 value is non-zero, then also set the MEM_Cleared flag so that
    /// NULL values will not compare equal even if SQLITE_NULLEQ is set on Ne or
    /// Eq.
    Null {
        /// First register to set to NULL
        dest: Reg,
        /// Number of consecutive registers to set (default 1)
        count: i32,
    },

    // =========================================================================
    // Arithmetic - Binary operations on registers
    // =========================================================================
    /// Add the value in register P1 to the value in register P2 and store the
    /// result in register P3. If either input is NULL, the result is NULL.
    Add {
        /// Left operand register
        lhs: Reg,
        /// Right operand register
        rhs: Reg,
        /// Destination register
        dest: Reg,
    },

    /// Subtract the value in register P1 from the value in register P2 and
    /// store the result in register P3. If either input is NULL, the result is
    /// NULL.
    Subtract {
        /// Left operand register (minuend)
        lhs: Reg,
        /// Right operand register (subtrahend)
        rhs: Reg,
        /// Destination register
        dest: Reg,
    },

    /// Multiply the value in register P1 by the value in register P2 and store
    /// the result in register P3. If either input is NULL, the result is NULL.
    Multiply {
        /// Left operand register
        lhs: Reg,
        /// Right operand register
        rhs: Reg,
        /// Destination register
        dest: Reg,
    },

    /// Divide the value in register P1 by the value in register P2 and store
    /// the result in register P3 (P3=P2/P1). If the value in register P1 is
    /// zero, then the result is NULL. If either input is NULL, the result is
    /// NULL.
    Divide {
        /// Dividend register (numerator)
        lhs: Reg,
        /// Divisor register (denominator)
        rhs: Reg,
        /// Destination register
        dest: Reg,
    },

    /// Compute the remainder after integer register P2 is divided by register
    /// P1 and store the result in register P3. If the value in register P1 is
    /// zero the result is NULL. If either operand is NULL, the result is NULL.
    Remainder {
        /// Dividend register
        lhs: Reg,
        /// Divisor register
        rhs: Reg,
        /// Destination register
        dest: Reg,
    },

    /// Add the text in register P1 onto the end of the text in register P2 and
    /// store the result in register P3. If either the P1 or P2 text are NULL
    /// then store NULL in P3.
    ///
    /// P3 = P2 || P1
    ///
    /// It is illegal for P1 and P3 to be the same register. Sometimes, if P3 is
    /// the same register as P2, the implementation is able to avoid a memcpy().
    Concat {
        /// Left string register
        lhs: Reg,
        /// Right string register
        rhs: Reg,
        /// Destination register
        dest: Reg,
    },

    // =========================================================================
    // Bitwise Operations
    // =========================================================================
    /// Take the bit-wise AND of the values in register P1 and P2 and store the
    /// result in register P3. If either input is NULL, the result is NULL.
    BitAnd {
        /// Left operand
        lhs: Reg,
        /// Right operand
        rhs: Reg,
        /// Destination register
        dest: Reg,
    },

    /// Take the bit-wise OR of the values in register P1 and P2 and store the
    /// result in register P3. If either input is NULL, the result is NULL.
    BitOr {
        /// Left operand
        lhs: Reg,
        /// Right operand
        rhs: Reg,
        /// Destination register
        dest: Reg,
    },

    /// Shift the integer value in register P2 to the left by the number of bits
    /// specified by the integer in register P1. Store the result in register
    /// P3. If either input is NULL, the result is NULL.
    ShiftLeft {
        /// Left operand
        lhs: Reg,
        /// Right operand
        rhs: Reg,
        /// Destination register
        dest: Reg,
    },

    /// Shift the integer value in register P2 to the right by the number of
    /// bits specified by the integer in register P1. Store the result in
    /// register P3. If either input is NULL, the result is NULL.
    ShiftRight {
        /// Left operand
        lhs: Reg,
        /// Right operand
        rhs: Reg,
        /// Destination register
        dest: Reg,
    },

    /// Interpret the content of register P1 as an integer. Store the
    /// ones-complement of the P1 value into register P2. If P1 holds a NULL
    /// then store a NULL in P2.
    BitNot {
        /// Source register
        src: Reg,
        /// Destination register
        dest: Reg,
    },

    // =========================================================================
    // Logical Operations
    // =========================================================================
    /// Interpret the value in register P1 as a boolean value. Store the boolean
    /// complement in register P2. If the value in register P1 is NULL, then a
    /// NULL is stored in P2.
    Not {
        /// Source register
        src: Reg,
        /// Destination register
        dest: Reg,
    },

    /// Add the constant P2 to the value in register P1. The result is always an
    /// integer.
    ///
    /// To force any register to be an integer, just add 0.
    AddImm {
        /// Register to modify
        dest: Reg,
        /// Immediate value to add
        value: i32,
    },

    // =========================================================================
    // Register Operations - Copy and move values
    // =========================================================================
    /// Copy the `count` registers from `src` into the `count` registers from
    /// `dest` (a deep copy: strings and blobs are duplicated). See also
    /// `SCopy`.
    ///
    /// Emitted with P3 = `count - 1` (SQLite copies P3 + 1 registers).
    /// [`finish`] rejects a `count` below 1, and `src == dest` (SQLite would
    /// free a string before copying it onto itself). Overlapping ranges copy
    /// one register at a time, from the first.
    ///
    /// [`finish`]: crate::ProgramBuilder::finish
    Copy {
        /// Source register (first in range)
        src: Reg,
        /// Destination register (first in range)
        dest: Reg,
        /// Number of registers to copy
        count: i32,
    },

    /// Make a shallow copy of register P1 into register P2.
    ///
    /// This instruction makes a shallow copy of the value. If the value is a
    /// string or blob, then the copy is only a pointer to the original and
    /// hence if the original changes so will the copy. Worse, if the original
    /// is deallocated, the copy becomes invalid. Thus the program must
    /// guarantee that the original will not change during the lifetime of the
    /// copy. Use Copy to make a complete copy.
    SCopy {
        /// Source register
        src: Reg,
        /// Destination register
        dest: Reg,
    },

    /// Move the `count` registers from `src` into the `count` registers from
    /// `dest`, leaving the sources NULL. [`finish`] rejects a `count` below 1
    /// (SQLite would loop until it ran off the registers) and overlapping
    /// ranges.
    ///
    /// [`finish`]: crate::ProgramBuilder::finish
    Move {
        /// Source register (first in range)
        src: Reg,
        /// Destination register (first in range)
        dest: Reg,
        /// Number of registers to move
        count: i32,
    },

    /// Transfer the integer value held in register P1 into register P2.
    ///
    /// This is an optimized version of SCopy that works only for integer
    /// values.
    IntCopy {
        /// Source register
        src: Reg,
        /// Destination register
        dest: Reg,
    },

    // =========================================================================
    // Control Flow
    // =========================================================================
    /// Exit immediately. All open cursors, etc are closed automatically.
    ///
    /// P1 is the result code returned by sqlite3_exec(), sqlite3_reset(), or
    /// sqlite3_finalize(). For a normal halt, this should be SQLITE_OK (0). For
    /// errors, it can be some other value. If P1!=0 then P2 will determine
    /// whether or not to rollback the current transaction. Do not rollback if
    /// P2==OE_Fail. Do the rollback if P2==OE_Rollback. If P2==OE_Abort, then
    /// back out all changes that have occurred during this execution of the
    /// VDBE, but do not rollback the transaction.
    ///
    /// If P3 is not zero and P4 is NULL, then P3 is a register that holds the
    /// text of an error message.
    ///
    /// If P3 is zero and P4 is not null then the error message string is held
    /// in P4.
    ///
    /// P5 is a value between 1 and 4, inclusive, then the P4 error message
    /// string is modified as follows:
    ///
    /// 1: NOT NULL constraint failed: P4 2: UNIQUE constraint failed: P4 3:
    /// CHECK constraint failed: P4 4: FOREIGN KEY constraint failed: P4
    ///
    /// If P3 is zero and P5 is not zero and P4 is NULL, then everything after
    /// the ":" is omitted.
    ///
    /// There is an implied "Halt 0 0 0" instruction inserted at the very end of
    /// every program. So a jump past the last instruction of the program is the
    /// same as executing Halt.
    Halt,

    /// Exit immediately. All open cursors, etc are closed automatically.
    ///
    /// P1 is the result code returned by sqlite3_exec(), sqlite3_reset(), or
    /// sqlite3_finalize(). For a normal halt, this should be SQLITE_OK (0). For
    /// errors, it can be some other value. If P1!=0 then P2 will determine
    /// whether or not to rollback the current transaction. Do not rollback if
    /// P2==OE_Fail. Do the rollback if P2==OE_Rollback. If P2==OE_Abort, then
    /// back out all changes that have occurred during this execution of the
    /// VDBE, but do not rollback the transaction.
    ///
    /// If P3 is not zero and P4 is NULL, then P3 is a register that holds the
    /// text of an error message.
    ///
    /// If P3 is zero and P4 is not null then the error message string is held
    /// in P4.
    ///
    /// P5 is a value between 1 and 4, inclusive, then the P4 error message
    /// string is modified as follows:
    ///
    /// 1: NOT NULL constraint failed: P4 2: UNIQUE constraint failed: P4 3:
    /// CHECK constraint failed: P4 4: FOREIGN KEY constraint failed: P4
    ///
    /// If P3 is zero and P5 is not zero and P4 is NULL, then everything after
    /// the ":" is omitted.
    ///
    /// There is an implied "Halt 0 0 0" instruction inserted at the very end of
    /// every program. So a jump past the last instruction of the program is the
    /// same as executing Halt.
    HaltWithError {
        /// Error code (SQLITE_OK for normal halt)
        error_code: i32,
        /// What to do on error: `OE_*`, 1 = rollback the transaction, 2 =
        /// abort (back out this statement), 3 = fail (keep its changes)
        on_error: i32,
    },

    /// Exit immediately with an error code and an error message (Halt with P4).
    ///
    /// This is `Halt P1=error_code P2=on_error P4=message`. The message is
    /// reported by `Program::step()` as the error message.
    HaltWithMessage {
        /// Error code (e.g. SQLITE_ERROR)
        error_code: i32,
        /// What to do on error: `OE_*`, 1 = rollback the transaction, 2 =
        /// abort (back out this statement), 3 = fail (keep its changes)
        on_error: i32,
        /// Error message
        message: String,
    },

    /// If register `src` is NULL, halt like `HaltWithMessage` with
    /// `error_code`, `on_error` and `message` (`step` returns the error).
    /// Otherwise, do nothing. SQLite uses it for NOT NULL constraints.
    ///
    /// Emitted as `HaltIfNull P1=error_code P2=on_error P3=src P4=message`.
    HaltIfNull {
        /// Register to test
        src: Reg,
        /// Error code if NULL (e.g. SQLITE_CONSTRAINT); 0 halts normally
        error_code: i32,
        /// What to do on error: `OE_*`, 1 = rollback the transaction, 2 =
        /// abort (back out this statement), 3 = fail (keep its changes)
        on_error: i32,
        /// Error message
        message: String,
    },

    /// An unconditional jump to address P2. The next instruction executed will
    /// be the one at index P2 from the beginning of the program.
    ///
    /// The P1 parameter is not actually used by this opcode. However, it is
    /// sometimes set to 1 instead of 0 as a hint to the command-line shell that
    /// this Goto is the bottom of a loop and that the lines from P2 down to the
    /// current line should be indented for EXPLAIN output.
    Goto {
        /// Target instruction address
        target: Label,
    },

    /// Write the current address onto register P1 and then jump to address P2.
    Gosub {
        /// Register to store return address
        return_reg: Reg,
        /// Target instruction address
        target: Label,
    },

    /// Jump to the address stored in register P1. If P1 is a return address
    /// register, then this accomplishes a return from a subroutine.
    ///
    /// If P3 is 1, then the jump is only taken if register P1 holds an integer
    /// values, otherwise execution falls through to the next opcode, and the
    /// Return becomes a no-op. If P3 is 0, then register P1 must hold an
    /// integer or else an assert() is raised. P3 should be set to 1 when this
    /// opcode is used in combination with BeginSubrtn, and set to 0 otherwise.
    ///
    /// The value in register P1 is unchanged by this opcode.
    ///
    /// P2 is not used by the byte-code engine. However, if P2 is positive and
    /// also less than the current address, then the "EXPLAIN" output formatter
    /// in the CLI will indent all opcodes from the P2 opcode up to be not
    /// including the current Return. P2 should be the first opcode in the
    /// subroutine from which this opcode is returning. Thus the P2 value is a
    /// byte-code indentation hint. See tag-20220407a in wherecode.c and
    /// shell.c.
    Return {
        /// Register containing return address
        return_reg: Reg,
    },

    /// Jump to P2 if the value in register P1 is true. The value is considered
    /// true if it is numeric and non-zero. If the value in P1 is NULL then take
    /// the jump if and only if P3 is non-zero.
    If {
        /// Register to test
        src: Reg,
        /// Target address if true
        target: Label,
        /// If true, treat NULL as true; if false, treat NULL as false
        jump_if_null: bool,
    },

    /// Jump to P2 if the value in register P1 is False. The value is considered
    /// false if it has a numeric value of zero. If the value in P1 is NULL then
    /// take the jump if and only if P3 is non-zero.
    IfNot {
        /// Register to test
        src: Reg,
        /// Target address if false
        target: Label,
        /// If true, treat NULL as true; if false, treat NULL as false
        jump_if_null: bool,
    },

    /// Jump to P2 if the value in register P1 is NULL.
    IsNull {
        /// Register to test
        src: Reg,
        /// Target address if NULL
        target: Label,
    },

    /// Jump to P2 if the value in register P1 is not NULL.
    NotNull {
        /// Register to test
        src: Reg,
        /// Target address if not NULL
        target: Label,
    },

    /// Fall through to the next instruction the first time this opcode is
    /// encountered on each invocation of the byte-code program. Jump to P2 on
    /// the second and all subsequent encounters during the same invocation.
    ///
    /// Top-level programs determine first invocation by comparing the P1
    /// operand against the P1 operand on the Init opcode at the beginning of
    /// the program. If the P1 values differ, then fall through and make the P1
    /// of this opcode equal to the P1 of Init. If P1 values are the same then
    /// take the jump.
    ///
    /// For subprograms, there is a bitmask in the VdbeFrame that determines
    /// whether or not the jump should be taken. The bitmask is necessary
    /// because the self-altering code trick does not work for recursive
    /// triggers.
    ///
    /// The P3 operand is not used directly by this opcode. However P3 is used
    /// by the code generator as follows: If this opcode is the start of a
    /// subroutine and that subroutine uses a Bloom filter, then P3 will be the
    /// register that holds that Bloom filter. See tag-202407032019 in the
    /// source code for implementation details.
    Once {
        /// Target address to jump to on subsequent executions
        target: Label,
    },

    /// Jump to the instruction at address P1, P2, or P3 depending on whether in
    /// the most recent Compare instruction the P1 vector was less than, equal
    /// to, or greater than the P2 vector, respectively.
    ///
    /// This opcode must immediately follow an Compare opcode.
    Jump {
        /// Target if negative
        neg: Label,
        /// Target if zero
        zero: Label,
        /// Target if positive
        pos: Label,
    },

    // =========================================================================
    // Comparison Operations - Compare and branch
    // =========================================================================
    /// Compare the values in register P1 and P3. If reg(P3)==reg(P1) then jump
    /// to address P2.
    ///
    /// `flags.affinity` (the SQLITE_AFF_MASK portion of P5) says how both
    /// inputs are coerced before the comparison: see [`CmpFlags::affinity`].
    /// With no affinity (P5 & SQLITE_AFF_MASK == 0), `None` or `Blob`, they are
    /// compared as they are. The conversions only apply to the comparison:
    /// SQLite restores the registers' types afterwards, so P1 and P3 keep
    /// their values.
    ///
    /// Once any conversions have taken place, and neither value is NULL, the
    /// values are compared. If both values are blobs then memcmp() is used to
    /// determine the results of the comparison. If both values are text, then
    /// the appropriate collating function specified in P4 is used to do the
    /// comparison. If P4 is not specified then memcmp() is used to compare text
    /// string. If both values are numeric, then a numeric comparison is used.
    /// If the two values are of different types, then numbers are considered
    /// less than strings and strings are considered less than blobs.
    ///
    /// If SQLITE_NULLEQ is set in P5 (`flags.null_eq`) then the result of comparison is always
    /// either true or false and is never NULL. If both operands are NULL then
    /// the result of comparison is true. If either operand is NULL then the
    /// result is false. If neither operand is NULL the result is the same as it
    /// would be if the SQLITE_NULLEQ flag were omitted from P5.
    ///
    /// This opcode saves the result of comparison for use by the new Jump
    /// opcode.
    Eq {
        /// Left operand register
        lhs: Reg,
        /// Right operand register
        rhs: Reg,
        /// Target address if equal
        target: Label,
        /// P5: affinity, `JUMPIFNULL` and `NULLEQ` (see [`CmpFlags`])
        flags: CmpFlags,
    },

    /// This works just like the Eq opcode except that the jump is taken if the
    /// operands in registers P1 and P3 are not equal. See the Eq opcode for
    /// additional information.
    Ne {
        /// Left operand register
        lhs: Reg,
        /// Right operand register
        rhs: Reg,
        /// Target address if not equal
        target: Label,
        /// P5: affinity, `JUMPIFNULL` and `NULLEQ` (see [`CmpFlags`])
        flags: CmpFlags,
    },

    /// Compare the values in register P1 and P3. If reg(P3)<reg(P1) then jump
    /// to address P2.
    ///
    /// If the SQLITE_JUMPIFNULL bit of P5 (`flags.jump_if_null`) is set and either reg(P1) or reg(P3)
    /// is NULL then the take the jump. If the SQLITE_JUMPIFNULL bit is clear
    /// then fall through if either operand is NULL.
    ///
    /// `flags.affinity` (the SQLITE_AFF_MASK portion of P5) says how both
    /// inputs are coerced before the comparison: see [`CmpFlags::affinity`].
    /// With no affinity (P5 & SQLITE_AFF_MASK == 0), `None` or `Blob`, they are
    /// compared as they are. The conversions only apply to the comparison:
    /// SQLite restores the registers' types afterwards, so P1 and P3 keep
    /// their values.
    ///
    /// Once any conversions have taken place, and neither value is NULL, the
    /// values are compared. If both values are blobs then memcmp() is used to
    /// determine the results of the comparison. If both values are text, then
    /// the appropriate collating function specified in P4 is used to do the
    /// comparison. If P4 is not specified then memcmp() is used to compare text
    /// string. If both values are numeric, then a numeric comparison is used.
    /// If the two values are of different types, then numbers are considered
    /// less than strings and strings are considered less than blobs.
    ///
    /// This opcode saves the result of comparison for use by the new Jump
    /// opcode.
    Lt {
        /// Left operand register
        lhs: Reg,
        /// Right operand register
        rhs: Reg,
        /// Target address if less than
        target: Label,
        /// P5: affinity, `JUMPIFNULL` and `NULLEQ` (see [`CmpFlags`])
        flags: CmpFlags,
    },

    /// This works just like the Lt opcode except that the jump is taken if the
    /// content of register P3 is less than or equal to the content of register
    /// P1. See the Lt opcode for additional information.
    Le {
        /// Left operand register
        lhs: Reg,
        /// Right operand register
        rhs: Reg,
        /// Target address if less than or equal
        target: Label,
        /// P5: affinity, `JUMPIFNULL` and `NULLEQ` (see [`CmpFlags`])
        flags: CmpFlags,
    },

    /// This works just like the Lt opcode except that the jump is taken if the
    /// content of register P3 is greater than the content of register P1. See
    /// the Lt opcode for additional information.
    Gt {
        /// Left operand register
        lhs: Reg,
        /// Right operand register
        rhs: Reg,
        /// Target address if greater than
        target: Label,
        /// P5: affinity, `JUMPIFNULL` and `NULLEQ` (see [`CmpFlags`])
        flags: CmpFlags,
    },

    /// This works just like the Lt opcode except that the jump is taken if the
    /// content of register P3 is greater than or equal to the content of
    /// register P1. See the Lt opcode for additional information.
    Ge {
        /// Left operand register
        lhs: Reg,
        /// Right operand register
        rhs: Reg,
        /// Target address if greater than or equal
        target: Label,
        /// P5: affinity, `JUMPIFNULL` and `NULLEQ` (see [`CmpFlags`])
        flags: CmpFlags,
    },

    // =========================================================================
    // Register Tests
    // =========================================================================
    /// Register P1 must contain an integer. If the value of register P1 is 1 or
    /// greater, subtract P3 from the value in P1 and jump to P2.
    ///
    /// If the initial value of register P1 is less than 1, then the value is
    /// unchanged and control passes through to the next instruction.
    IfPos {
        /// Register to test
        src: Reg,
        /// Target address if positive
        target: Label,
        /// Decrement amount (usually 0 or 1)
        decrement: i32,
    },

    /// Register P1 must contain an integer. If the content of register P1 is
    /// initially greater than zero, then decrement the value in register P1. If
    /// it is non-zero (negative or positive) and then also jump to P2. If
    /// register P1 is initially zero, leave it unchanged and fall through.
    IfNotZero {
        /// Register to test and decrement
        src: Reg,
        /// Target address if not zero
        target: Label,
    },

    /// Register P1 must hold an integer. Decrement the value in P1 and jump to
    /// P2 if the new value is exactly zero.
    DecrJumpZero {
        /// Register to decrement
        src: Reg,
        /// Target address if zero after decrement
        target: Label,
    },

    /// Force the value in register P1 to be an integer. If the value in P1 is
    /// not an integer and cannot be converted into an integer without data
    /// loss, then jump immediately to P2, or if P2==0 raise an SQLITE_MISMATCH
    /// exception.
    MustBeInt {
        /// Register to convert
        src: Reg,
        /// Target address if not convertible
        target: Label,
    },

    // =========================================================================
    // Result Output
    // =========================================================================
    /// The registers P1 through P1+P2-1 contain a single row of results. This
    /// opcode causes the sqlite3_step() call to terminate with an SQLITE_ROW
    /// return code and it sets up the sqlite3_stmt structure to provide access
    /// to the r(P1)..r(P1+P2-1) values as the result row.
    ResultRow {
        /// First register of result row
        start: Reg,
        /// Number of columns
        count: i32,
    },

    // =========================================================================
    // Cursor Operations - Database access
    // =========================================================================
    /// Open a read-only cursor for the database table whose root page is P2 in
    /// a database file. The database file is determined by P3. P3==0 means the
    /// main database, P3==1 means the database used for temporary tables, and
    /// P3>1 means used the corresponding attached database. Give the new cursor
    /// an identifier of P1. The P1 values need not be contiguous but all P1
    /// values should be small integers. It is an error for P1 to be negative.
    ///
    /// Allowed P5 bits: 0x02 OPFLAG_SEEKEQ: This cursor will only be used for
    /// equality lookups (implemented as a pair of opcodes SeekGE/IdxGT of
    /// SeekLE/IdxLT)
    ///
    /// The P4 value may be either an integer (P4_INT32) or a pointer to a
    /// KeyInfo structure (P4_KEYINFO). If it is a pointer to a KeyInfo object,
    /// then table being opened must be an index b-tree where the KeyInfo object
    /// defines the content and collating sequence of that index b-tree.
    /// Otherwise, if P4 is an integer value, then the table being opened must
    /// be a table b-tree with a number of columns no less than the value of P4.
    ///
    /// See also: OpenWrite, ReopenIdx
    OpenRead {
        /// Cursor number
        cursor: Cursor,
        /// Root page number (or register if P5 has OPFLAG_P2ISREG)
        root_page: i32,
        /// Database index (0=main, 1=temp)
        db_num: i32,
        /// Number of columns `Column` may read (P4): at least one more than
        /// the highest column read. SQLite sizes the cursor from it, and a
        /// `Column` past it writes out of bounds.
        num_columns: i32,
    },

    /// Open a read/write cursor named P1 on the table or index whose root page
    /// is P2 (or whose root page is held in register P2 if the OPFLAG_P2ISREG
    /// bit is set in P5 - see below).
    ///
    /// The P4 value may be either an integer (P4_INT32) or a pointer to a
    /// KeyInfo structure (P4_KEYINFO). If it is a pointer to a KeyInfo object,
    /// then table being opened must be an index b-tree where the KeyInfo object
    /// defines the content and collating sequence of that index b-tree.
    /// Otherwise, if P4 is an integer value, then the table being opened must
    /// be a table b-tree with a number of columns no less than the value of P4.
    ///
    /// Allowed P5 bits: 0x02 OPFLAG_SEEKEQ: This cursor will only be used for
    /// equality lookups (implemented as a pair of opcodes SeekGE/IdxGT of
    /// SeekLE/IdxLT) 0x08 OPFLAG_FORDELETE: This cursor is used only to seek
    /// and subsequently delete entries in an index btree. This is a hint to the
    /// storage engine that the storage engine is allowed to ignore. The hint is
    /// not used by the official SQLite b*tree storage engine, but is used by
    /// COMDB2. 0x10 OPFLAG_P2ISREG: Use the content of register P2 as the root
    /// page, not the value of P2 itself.
    ///
    /// This instruction works like OpenRead except that it opens the cursor in
    /// read/write mode.
    ///
    /// See also: OpenRead, ReopenIdx
    OpenWrite {
        /// Cursor number
        cursor: Cursor,
        /// Root page number (or register if P5 has OPFLAG_P2ISREG)
        root_page: i32,
        /// Database index (0=main, 1=temp)
        db_num: i32,
        /// Number of columns `Column` may read (P4): at least one more than
        /// the highest column read. SQLite sizes the cursor from it, and a
        /// `Column` past it writes out of bounds.
        num_columns: i32,
    },

    /// Open cursor `cursor` read-only on the index b-tree at `root_page`
    /// (an index of a table, as listed in `sqlite_schema`), ordered by
    /// `key_info`: the index's columns with their collations and ASC/DESC,
    /// plus one extra field for the rowid (`KeyInfo::with_extra(1)`).
    ///
    /// Emitted as `OpenRead` with the KeyInfo in P4.
    OpenReadIndex {
        /// Cursor number
        cursor: Cursor,
        /// Root page of the index
        root_page: i32,
        /// Database index (0=main, 1=temp)
        db_num: i32,
        /// How the index orders its entries
        key_info: KeyInfo,
    },

    /// Like [`Insn::OpenReadIndex`], read/write. Emitted as `OpenWrite`.
    OpenWriteIndex {
        /// Cursor number
        cursor: Cursor,
        /// Root page of the index
        root_page: i32,
        /// Database index (0=main, 1=temp)
        db_num: i32,
        /// How the index orders its entries
        key_info: KeyInfo,
    },

    /// Open a new cursor P1 to a transient table. The cursor is always opened
    /// read/write even if the main database is read-only. The ephemeral table
    /// is deleted automatically when the cursor is closed.
    ///
    /// If the cursor P1 is already opened on an ephemeral table, the table is
    /// cleared (all content is erased).
    ///
    /// P2 is the number of columns in the ephemeral table. The cursor points to
    /// a BTree table if P4==0 and to a BTree index if P4 is not 0. If P4 is not
    /// NULL, it points to a KeyInfo structure that defines the format of keys
    /// in the index.
    ///
    /// The P5 parameter can be a mask of the BTREE_* flags defined in btree.h.
    /// These flags control aspects of the operation of the btree. The
    /// BTREE_OMIT_JOURNAL and BTREE_SINGLE flags are added automatically.
    ///
    /// If P3 is positive, then reg\[P3\] is modified slightly so that it can be
    /// used as zero-length data for Insert. This is an optimization that avoids
    /// an extra Blob opcode to initialize that register.
    OpenEphemeral {
        /// Cursor number
        cursor: Cursor,
        /// Number of columns
        num_columns: i32,
    },

    /// Open cursor `cursor` on a new, empty transient index, ordered by
    /// `key_info`. It is deleted when the cursor is closed. Add entries with
    /// `IdxInsert`; find them with `Seek*`, `Found`, `NotFound`, `Idx*`.
    ///
    /// Emitted as `OpenEphemeral` with P2 = `key_info.num_columns()` and the
    /// KeyInfo in P4.
    OpenEphemeralIndex {
        /// Cursor number
        cursor: Cursor,
        /// How entries are ordered
        key_info: KeyInfo,
    },

    /// Close a cursor previously opened as P1. If P1 is not currently open,
    /// this instruction is a no-op.
    ///
    /// After this, the cursor must be opened again before anything reads it
    /// (`Column`, `Next`, `Rowid`, ...): SQLite dereferences a closed cursor
    /// unchecked, and `finish` cannot see which runs first.
    Close {
        /// Cursor number to close
        cursor: Cursor,
    },

    /// The next use of the Rowid or Column or Next instruction for P1 will
    /// refer to the first entry in the database table or index. If the table or
    /// index is empty, jump immediately to P2. If the table or index is not
    /// empty, fall through to the following instruction.
    ///
    /// If P2 is zero, that is an assertion that the P1 table is never empty and
    /// hence the jump will never be taken.
    ///
    /// This opcode leaves the cursor configured to move in forward order, from
    /// the beginning toward the end. In other words, the cursor is configured
    /// to use Next, not Prev.
    Rewind {
        /// Cursor number
        cursor: Cursor,
        /// Target address if table is empty
        target: Label,
    },

    /// Advance cursor P1 so that it points to the next key/data pair in its
    /// table or index. If there are no more key/value pairs then fall through
    /// to the following instruction. But if the cursor advance was successful,
    /// jump immediately to P2.
    ///
    /// The Next opcode is only valid following an SeekGT, SeekGE, or Rewind
    /// opcode used to position the cursor. Next is not allowed to follow
    /// SeekLT, SeekLE, or Last.
    ///
    /// The P1 cursor must be for a real table, not a pseudo-table. P1 must have
    /// been opened prior to this opcode or the program will segfault.
    ///
    /// The P3 value is a hint to the btree implementation. If P3==1, that means
    /// P1 is an SQL index and that this instruction could have been omitted if
    /// that index had been unique. P3 is usually 0. P3 is always either 0 or 1.
    ///
    /// If P5 is positive and the jump is taken, then event counter number P5-1
    /// in the prepared statement is incremented.
    ///
    /// See also: Prev
    Next {
        /// Cursor number
        cursor: Cursor,
        /// Target address if another row exists
        target: Label,
    },

    /// Back up cursor P1 so that it points to the previous key/data pair in its
    /// table or index. If there is no previous key/value pairs then fall
    /// through to the following instruction. But if the cursor backup was
    /// successful, jump immediately to P2.
    ///
    /// The Prev opcode is only valid following an SeekLT, SeekLE, or Last
    /// opcode used to position the cursor. Prev is not allowed to follow
    /// SeekGT, SeekGE, or Rewind.
    ///
    /// The P1 cursor must be for a real table, not a pseudo-table. If P1 is not
    /// open then the behavior is undefined.
    ///
    /// The P3 value is a hint to the btree implementation. If P3==1, that means
    /// P1 is an SQL index and that this instruction could have been omitted if
    /// that index had been unique. P3 is usually 0. P3 is always either 0 or 1.
    ///
    /// If P5 is positive and the jump is taken, then event counter number P5-1
    /// in the prepared statement is incremented.
    Prev {
        /// Cursor number
        cursor: Cursor,
        /// Target address if another row exists
        target: Label,
    },

    /// The next use of the Rowid or Column or Prev instruction for P1 will
    /// refer to the last entry in the database table or index. If the table or
    /// index is empty and P2>0, then jump immediately to P2. If P2 is 0 or if
    /// the table or index is not empty, fall through to the following
    /// instruction.
    ///
    /// This opcode leaves the cursor configured to move in reverse order, from
    /// the end toward the beginning. In other words, the cursor is configured
    /// to use Prev, not Next.
    Last {
        /// Cursor number
        cursor: Cursor,
        /// Target address if table is empty
        target: Label,
    },

    /// If cursor P1 refers to an SQL table (B-Tree that uses integer keys), use
    /// the value in register P3 as the key. If cursor P1 refers to an SQL
    /// index, then P3 is the first in an array of P4 registers that are used as
    /// an unpacked index key.
    ///
    /// Reposition cursor P1 so that it points to the smallest entry that is
    /// greater than or equal to the key value. If there are no records greater
    /// than or equal to the key and P2 is not zero, then jump to P2.
    ///
    /// If the cursor P1 was opened using the OPFLAG_SEEKEQ flag, then this
    /// opcode will either land on a record that exactly matches the key, or
    /// else it will cause a jump to P2. When the cursor is OPFLAG_SEEKEQ, this
    /// opcode must be followed by an IdxLE opcode with the same arguments. The
    /// IdxGT opcode will be skipped if this opcode succeeds, but the IdxGT
    /// opcode will be used on subsequent loop iterations. The OPFLAG_SEEKEQ
    /// flags is a hint to the btree layer to say that this is an equality
    /// search.
    ///
    /// This opcode leaves the cursor configured to move in forward order, from
    /// the beginning toward the end. In other words, the cursor is configured
    /// to use Next, not Prev.
    ///
    /// See also: Found, NotFound, SeekLt, SeekGt, SeekLe
    SeekGE {
        /// Cursor number
        cursor: Cursor,
        /// Target address if no matching row
        target: Label,
        /// Key register
        key: Reg,
        /// Index cursor: the number of key registers, at least 1 (P4).
        /// Table cursor: unused, 0 (the key is the integer in `key`).
        num_fields: i32,
    },

    /// If cursor P1 refers to an SQL table (B-Tree that uses integer keys), use
    /// the value in register P3 as a key. If cursor P1 refers to an SQL index,
    /// then P3 is the first in an array of P4 registers that are used as an
    /// unpacked index key.
    ///
    /// Reposition cursor P1 so that it points to the smallest entry that is
    /// greater than the key value. If there are no records greater than the key
    /// and P2 is not zero, then jump to P2.
    ///
    /// This opcode leaves the cursor configured to move in forward order, from
    /// the beginning toward the end. In other words, the cursor is configured
    /// to use Next, not Prev.
    ///
    /// See also: Found, NotFound, SeekLt, SeekGe, SeekLe
    SeekGT {
        /// Cursor number
        cursor: Cursor,
        /// Target address if no matching row
        target: Label,
        /// Key register
        key: Reg,
        /// Number of key columns
        num_fields: i32,
    },

    /// If cursor P1 refers to an SQL table (B-Tree that uses integer keys), use
    /// the value in register P3 as a key. If cursor P1 refers to an SQL index,
    /// then P3 is the first in an array of P4 registers that are used as an
    /// unpacked index key.
    ///
    /// Reposition cursor P1 so that it points to the largest entry that is less
    /// than or equal to the key value. If there are no records less than or
    /// equal to the key and P2 is not zero, then jump to P2.
    ///
    /// This opcode leaves the cursor configured to move in reverse order, from
    /// the end toward the beginning. In other words, the cursor is configured
    /// to use Prev, not Next.
    ///
    /// If the cursor P1 was opened using the OPFLAG_SEEKEQ flag, then this
    /// opcode will either land on a record that exactly matches the key, or
    /// else it will cause a jump to P2. When the cursor is OPFLAG_SEEKEQ, this
    /// opcode must be followed by an IdxLE opcode with the same arguments. The
    /// IdxGE opcode will be skipped if this opcode succeeds, but the IdxGE
    /// opcode will be used on subsequent loop iterations. The OPFLAG_SEEKEQ
    /// flags is a hint to the btree layer to say that this is an equality
    /// search.
    ///
    /// See also: Found, NotFound, SeekGt, SeekGe, SeekLt
    SeekLE {
        /// Cursor number
        cursor: Cursor,
        /// Target address if no matching row
        target: Label,
        /// Key register
        key: Reg,
        /// Number of key columns
        num_fields: i32,
    },

    /// If cursor P1 refers to an SQL table (B-Tree that uses integer keys), use
    /// the value in register P3 as a key. If cursor P1 refers to an SQL index,
    /// then P3 is the first in an array of P4 registers that are used as an
    /// unpacked index key.
    ///
    /// Reposition cursor P1 so that it points to the largest entry that is less
    /// than the key value. If there are no records less than the key and P2 is
    /// not zero, then jump to P2.
    ///
    /// This opcode leaves the cursor configured to move in reverse order, from
    /// the end toward the beginning. In other words, the cursor is configured
    /// to use Prev, not Next.
    ///
    /// See also: Found, NotFound, SeekGt, SeekGe, SeekLe
    SeekLT {
        /// Cursor number
        cursor: Cursor,
        /// Target address if no matching row
        target: Label,
        /// Key register
        key: Reg,
        /// Number of key columns
        num_fields: i32,
    },

    /// P1 is the index of a cursor open on an SQL table btree (with integer
    /// keys). If register P3 does not contain an integer or if P1 does not
    /// contain a record with rowid P3 then jump immediately to P2. Or, if P2 is
    /// 0, raise an SQLITE_CORRUPT error. If P1 does contain a record with rowid
    /// P3 then leave the cursor pointing at that record and fall through to the
    /// next instruction.
    ///
    /// The NotExists opcode performs the same operation, but with NotExists the
    /// P3 register must be guaranteed to contain an integer value. With this
    /// opcode, register P3 might not contain an integer.
    ///
    /// The NotFound opcode performs the same operation on index btrees (with
    /// arbitrary multi-value keys).
    ///
    /// This opcode leaves the cursor in a state where it cannot be advanced in
    /// either direction. In other words, the Next and Prev opcodes will not
    /// work following this opcode.
    ///
    /// See also: Found, NotFound, NoConflict, SeekRowid
    SeekRowid {
        /// Cursor number
        cursor: Cursor,
        /// Target address if not found
        target: Label,
        /// Register containing rowid
        rowid: Reg,
    },

    /// Interpret the data that cursor P1 points to as a structure built using
    /// the MakeRecord instruction. (See the MakeRecord opcode for additional
    /// information about the format of the data.) Extract the P2-th column from
    /// this record. If there are less than (P2+1) values in the record, extract
    /// a NULL.
    ///
    /// The value extracted is stored in register P3.
    ///
    /// If the record contains fewer than P2 fields, then extract a NULL. Or, if
    /// the P4 argument is a P4_MEM use the value of the P4 argument as the
    /// result.
    ///
    /// If the OPFLAG_LENGTHARG bit is set in P5 then the result is guaranteed
    /// to only be used by the length() function or the equivalent. The content
    /// of large blobs is not loaded, thus saving CPU cycles. If the
    /// OPFLAG_TYPEOFARG bit is set then the result will only be used by the
    /// typeof() function or the IS NULL or IS NOT NULL operators or the
    /// equivalent. In this case, all content loading can be omitted.
    Column {
        /// Cursor number
        cursor: Cursor,
        /// Column index (0-based)
        column: i32,
        /// Destination register
        dest: Reg,
    },

    /// Store in register P2 an integer which is the key of the table entry that
    /// P1 is currently point to.
    ///
    /// P1 can be either an ordinary table or a virtual table. There used to be
    /// a separate OP_VRowid opcode for use with virtual tables, but this one
    /// opcode now works for both table types.
    Rowid {
        /// Cursor number
        cursor: Cursor,
        /// Destination register
        dest: Reg,
    },

    /// Get a new integer record number (a.k.a "rowid") used as the key to a
    /// table. The record number is not previously used as a key in the database
    /// table that cursor P1 points to. The new record number is written written
    /// to register P2.
    ///
    /// If P3>0 then P3 is a register in the root frame of this VDBE that holds
    /// the largest previously generated record number. No new record numbers
    /// are allowed to be less than this value. When this value reaches its
    /// maximum, an SQLITE_FULL error is generated. The P3 register is updated
    /// with the ' generated record number. This P3 mechanism is used to help
    /// implement the AUTOINCREMENT feature.
    NewRowid {
        /// Cursor number
        cursor: Cursor,
        /// Destination register for new rowid
        dest: Reg,
        /// Previous rowid hint register (or 0)
        prev_rowid: Option<Reg>,
    },

    /// Write an entry into the table of cursor P1. A new entry is created if it
    /// doesn't already exist or the data for an existing entry is overwritten.
    /// The data is the value MEM_Blob stored in register number P2. The key is
    /// stored in register P3. The key must be a MEM_Int.
    ///
    /// If the OPFLAG_NCHANGE flag of P5 is set, then the row change count is
    /// incremented (otherwise not). If the OPFLAG_LASTROWID flag of P5 is set,
    /// then rowid is stored for subsequent return by the
    /// sqlite3_last_insert_rowid() function (otherwise it is unmodified).
    ///
    /// If the OPFLAG_USESEEKRESULT flag of P5 is set, the implementation might
    /// run faster by avoiding an unnecessary seek on cursor P1. However, the
    /// OPFLAG_USESEEKRESULT flag must only be set if there have been no prior
    /// seeks on the cursor or if the most recent seek used a key equal to P3.
    ///
    /// If the OPFLAG_ISUPDATE flag is set, then this opcode is part of an
    /// UPDATE operation. Otherwise (if the flag is clear) then this opcode is
    /// part of an INSERT operation. The difference is only important to the
    /// update hook.
    ///
    /// Parameter P4 may point to a Table structure, or may be NULL. If it is
    /// not NULL, then the update-hook (sqlite3.xUpdateCallback) is invoked
    /// following a successful insert.
    ///
    /// (WARNING/TODO: If P1 is a pseudo-cursor and P2 is dynamically allocated,
    /// then ownership of P2 is transferred to the pseudo-cursor and register P2
    /// becomes ephemeral. If the cursor is changed, the value of register P2
    /// will then change. Make sure this does not cause any problems.)
    ///
    /// This instruction only works on tables. The equivalent instruction for
    /// indices is IdxInsert.
    Insert {
        /// Cursor number
        cursor: Cursor,
        /// Register containing row data
        data: Reg,
        /// Register containing rowid
        rowid: Reg,
    },

    /// Delete the record at which the P1 cursor is currently pointing.
    ///
    /// If the OPFLAG_SAVEPOSITION bit of the P5 parameter is set, then the
    /// cursor will be left pointing at either the next or the previous record
    /// in the table. If it is left pointing at the next record, then the next
    /// Next instruction will be a no-op. As a result, in this case it is ok to
    /// delete a record from within a Next loop. If OPFLAG_SAVEPOSITION bit of
    /// P5 is clear, then the cursor will be left in an undefined state.
    ///
    /// If the OPFLAG_AUXDELETE bit is set on P5, that indicates that this
    /// delete is one of several associated with deleting a table row and all
    /// its associated index entries. Exactly one of those deletes is the
    /// "primary" delete. The others are all on OPFLAG_FORDELETE cursors or else
    /// are marked with the AUXDELETE flag.
    ///
    /// If the OPFLAG_NCHANGE (0x01) flag of P2 (NB: P2 not P5) is set, then the
    /// row change count is incremented (otherwise not).
    ///
    /// If the OPFLAG_ISNOOP (0x40) flag of P2 (not P5!) is set, then the
    /// pre-update-hook for deletes is run, but the btree is otherwise
    /// unchanged. This happens when the Delete is to be shortly followed by an
    /// Insert with the same key, causing the btree entry to be overwritten.
    ///
    /// P1 must not be pseudo-table. It has to be a real table with multiple
    /// rows.
    ///
    /// If P4 is not NULL then it points to a Table object. In this case either
    /// the update or pre-update hook, or both, may be invoked. The P1 cursor
    /// must have been positioned using NotFound prior to invoking this opcode
    /// in this case. Specifically, if one is configured, the pre-update hook is
    /// invoked if P4 is not NULL. The update-hook is invoked if one is
    /// configured, P4 is not NULL, and the OPFLAG_NCHANGE flag is set in P2.
    ///
    /// If the OPFLAG_ISUPDATE flag is set in P2, then P3 contains the address
    /// of the memory cell that contains the value that the rowid of the row
    /// will be set to by the update.
    Delete {
        /// Cursor number
        cursor: Cursor,
    },

    /// Convert P2 registers beginning with P1 into the record format use as a
    /// data record in a database table or as a key in an index. The Column
    /// opcode can decode the record later.
    ///
    /// P4 may be a string that is P2 characters long. The N-th character of the
    /// string indicates the column affinity that should be used for the N-th
    /// field of the index key.
    ///
    /// The mapping from character to affinity is given by the SQLITE_AFF_
    /// macros defined in sqliteInt.h.
    ///
    /// If P4 is NULL then all index fields have the affinity BLOB.
    ///
    /// In this crate, `affinities` is that string: `affinities[n]` is applied
    /// to register `start + n` (in place) before the record is built. It may
    /// be shorter than `count`, and the remaining registers are used as they
    /// are; an empty list means no affinity at all (P4 NULL). A list longer
    /// than `count` is rejected by [`finish`] with [`Error::InvalidInsn`].
    ///
    /// [`finish`]: crate::ProgramBuilder::finish
    /// [`Error::InvalidInsn`]: crate::Error::InvalidInsn
    ///
    /// The meaning of P5 depends on whether or not the SQLITE_ENABLE_NULL_TRIM
    /// compile-time option is enabled:
    ///
    /// * If SQLITE_ENABLE_NULL_TRIM is enabled, then the P5 is the index of the
    ///   right-most table that can be null-trimmed.
    ///
    /// * If SQLITE_ENABLE_NULL_TRIM is omitted, then P5 has the value
    ///   OPFLAG_NOCHNG_MAGIC if the MakeRecord opcode is allowed to accept
    ///   no-change records with serial_type 10. This value is only used
    ///   inside an assert() and does not affect the end result.
    MakeRecord {
        /// First register of data
        start: Reg,
        /// Number of registers
        count: i32,
        /// Destination register for record
        dest: Reg,
        /// Affinities applied to the first `affinities.len()` registers
        affinities: Vec<Affinity>,
    },

    // =========================================================================
    // Index Operations
    // =========================================================================
    /// Register P2 holds an SQL index key made using the MakeRecord
    /// instructions. This opcode writes that key into the index P1. Data for
    /// the entry is nil.
    ///
    /// If P4 is not zero, then it is the number of values in the unpacked key
    /// of reg(P2). In that case, P3 is the index of the first register for the
    /// unpacked key. The availability of the unpacked key can sometimes be an
    /// optimization.
    ///
    /// If P5 has the OPFLAG_APPEND bit set, that is a hint to the b-tree layer
    /// that this insert is likely to be an append.
    ///
    /// If P5 has the OPFLAG_NCHANGE bit set, then the change counter is
    /// incremented by this instruction. If the OPFLAG_NCHANGE bit is clear,
    /// then the change counter is unchanged.
    ///
    /// If the OPFLAG_USESEEKRESULT flag of P5 is set, the implementation might
    /// run faster by avoiding an unnecessary seek on cursor P1. However, the
    /// OPFLAG_USESEEKRESULT flag must only be set if there have been no prior
    /// seeks on the cursor or if the most recent seek used a key equivalent to
    /// P2.
    ///
    /// This instruction only works for indices. The equivalent instruction for
    /// tables is Insert.
    IdxInsert {
        /// Cursor number (index)
        cursor: Cursor,
        /// Register containing key
        key: Reg,
    },

    /// The content of P5 registers starting at register P2 form an unpacked
    /// index key. This opcode removes that entry from the index opened by
    /// cursor P1. (P3, an optional record to compare with, is 0.)
    ///
    /// **The entry must exist.** When it doesn't, SQLite looks for a near
    /// match through the `Index` object that its own code generator passes in
    /// P4, before raising SQLITE_CORRUPT_INDEX. This crate can't supply that
    /// object, so a missing key dereferences a NULL `Index` pointer.
    IdxDelete {
        /// Cursor number (index)
        cursor: Cursor,
        /// Key register
        key: Reg,
        /// Number of key fields
        num_fields: i32,
    },

    /// Write into register P2 an integer which is the last entry in the record
    /// at the end of the index key pointed to by cursor P1. This integer should
    /// be the rowid of the table entry to which this index entry points.
    ///
    /// See also: Rowid, MakeRecord.
    IdxRowid {
        /// Cursor number
        cursor: Cursor,
        /// Destination register
        dest: Reg,
    },

    // =========================================================================
    // Program Initialization
    // =========================================================================
    /// Programs contain a single instance of this opcode as the very first
    /// opcode.
    ///
    /// If tracing is enabled (by the sqlite3_trace()) interface, then the UTF-8
    /// string contained in P4 is emitted on the trace callback. Or if P4 is
    /// blank, use the string returned by sqlite3_sql().
    ///
    /// If P2 is not zero, jump to instruction P2.
    ///
    /// Increment the value of P1 so that Once opcodes will jump the first time
    /// they are evaluated for this run.
    ///
    /// If P3 is not zero, then it is an address to jump to if an SQLITE_CORRUPT
    /// error is encountered.
    ///
    /// Every program already starts with one (at address 0, jumping to the
    /// register setup), so [`finish`] rejects this instruction with
    /// [`Error::InvalidInsn`]: SQLite resolves labels only after the last
    /// `Init`, and the ones before a second `Init` would stay unresolved.
    ///
    /// [`finish`]: crate::ProgramBuilder::finish
    /// [`Error::InvalidInsn`]: crate::Error::InvalidInsn
    Init {
        /// Target address to begin execution
        target: Label,
    },

    // =========================================================================
    // Coroutines
    // =========================================================================
    /// Set up register P1 so that it will Yield to the coroutine located at
    /// address P3.
    ///
    /// If P2!=0 then the coroutine implementation immediately follows this
    /// opcode. So jump over the coroutine implementation to address P2.
    ///
    /// See also: EndCoroutine
    InitCoroutine {
        /// Coroutine register
        coroutine: Reg,
        /// Initial entry point
        target: Label,
        /// End address
        end: Label,
    },

    /// Swap the program counter with the value in register P1. This has the
    /// effect of yielding to a coroutine.
    ///
    /// If the coroutine that is launched by this instruction ends with Yield or
    /// Return then continue to the next instruction. But if the coroutine
    /// launched by this instruction ends with EndCoroutine, then jump to P2
    /// rather than continuing with the next instruction.
    ///
    /// See also: InitCoroutine
    Yield {
        /// Coroutine register
        coroutine: Reg,
    },

    /// The instruction at the address in register P1 is a Yield. Jump to the P2
    /// parameter of that Yield. After the jump, the value register P1 is left
    /// with a value such that subsequent OP_Yields go back to the this same
    /// EndCoroutine instruction.
    ///
    /// See also: InitCoroutine
    EndCoroutine {
        /// Coroutine register
        coroutine: Reg,
    },

    // =========================================================================
    // Aggregation
    // =========================================================================
    /// Call the aggregate SQL function `name` (as `sum`, `count`,
    /// `group_concat`) on registers `args..args+num_args`, accumulating into
    /// register `accum`. Start `accum` as NULL, step once per row, then read
    /// the result with `AggFinal`. Use one accumulator per aggregate.
    ///
    /// Emitted with P2 = `args`, P3 = `accum`, P4 the function's FuncDef,
    /// P5 = `num_args`. [`finish`] returns [`Error::Function`] if there is no
    /// such aggregate (see [`Insn::Function`] for what is not callable).
    ///
    /// [`finish`]: crate::ProgramBuilder::finish
    /// [`Error::Function`]: crate::Error::Function
    AggStep {
        /// Function name, any case
        name: String,
        /// First argument register
        args: Reg,
        /// Number of arguments
        num_args: i32,
        /// Accumulator register
        accum: Reg,
    },

    /// Like `AggStep`, but call the aggregate's inverse: remove the row from
    /// the accumulator (for sliding window frames; `AggValue` reads the
    /// current value). Only aggregates usable as window functions have one
    /// (`sum`, `total`, `avg`, `count`, `group_concat`, ...).
    ///
    /// Only remove rows an earlier `AggStep` added, oldest first, as a window
    /// frame does: some aggregates (`group_concat`) corrupt their state
    /// otherwise, and SQLite checks this only in debug builds.
    AggInverse {
        /// Function name, any case
        name: String,
        /// First argument register
        args: Reg,
        /// Number of arguments
        num_args: i32,
        /// Accumulator register
        accum: Reg,
    },

    /// Finish the aggregate in register `accum` and replace it with the
    /// result. `num_args` and `name` must match the `AggStep`s (with no
    /// steps, the result is that of an empty set: 0 for `count`, NULL for
    /// `sum`).
    AggFinal {
        /// Function name, any case
        name: String,
        /// Number of arguments the steps took
        num_args: i32,
        /// Accumulator register
        accum: Reg,
    },

    /// Store the current value of the aggregate in register `accum` in
    /// register `dest`, leaving the aggregate running (window functions).
    AggValue {
        /// Function name, any case
        name: String,
        /// Number of arguments the steps took
        num_args: i32,
        /// Accumulator register
        accum: Reg,
        /// Destination register
        dest: Reg,
    },

    /// Call the scalar SQL function `name` (as `abs`, `substr`, `printf`) on
    /// registers `args..args+num_args` and store the result in `dest`, which
    /// must not be one of the arguments.
    ///
    /// Emitted with P2 = `args`, P3 = `dest` and an `sqlite3_context` for the
    /// function in P4. A function that compares text (`min`, `max`,
    /// `instr`, ...) reads its collating sequence from a `CollSeq` just
    /// before it; unless the previous instruction is one, a BINARY `CollSeq`
    /// is added first, so the call takes two addresses.
    ///
    /// [`finish`] returns [`Error::Function`] if there is no such function
    /// with `num_args` arguments, or it is an aggregate, part of SQL syntax
    /// (`coalesce`, `iif`, `likely`, ...: inline functions SQLite compiles
    /// specially) or a window-only function (`row_number`, `lag`, ...).
    ///
    /// [`finish`]: crate::ProgramBuilder::finish
    /// [`Error::Function`]: crate::Error::Function
    Function {
        /// Function name, any case
        name: String,
        /// First argument register
        args: Reg,
        /// Number of arguments
        num_args: i32,
        /// Destination register
        dest: Reg,
    },

    /// Like `Function`, for a context that requires a deterministic function
    /// (a CHECK constraint or index expression): a non-deterministic one
    /// (`random()`, `date('now')`) fails at run time.
    PureFunc {
        /// Function name, any case
        name: String,
        /// First argument register
        args: Reg,
        /// Number of arguments
        num_args: i32,
        /// Destination register
        dest: Reg,
    },

    // =========================================================================
    // Logical Operations
    // =========================================================================
    /// Take the logical AND of the values in registers P1 and P2 and write the
    /// result into register P3.
    ///
    /// If either P1 or P2 is 0 (false) then the result is 0 even if the other
    /// input is NULL. A NULL and true or two NULLs give a NULL output.
    And {
        /// First operand register
        lhs: Reg,
        /// Second operand register
        rhs: Reg,
        /// Destination register
        dest: Reg,
    },

    /// Take the logical OR of the values in register P1 and P2 and store the
    /// answer in register P3.
    ///
    /// If either P1 or P2 is nonzero (true) then the result is 1 (true) even if
    /// the other input is NULL. A NULL and false or two NULLs give a NULL
    /// output.
    Or {
        /// First operand register
        lhs: Reg,
        /// Second operand register
        rhs: Reg,
        /// Destination register
        dest: Reg,
    },

    // =========================================================================
    // Type Operations
    // =========================================================================
    /// Force the value in register P1 to be the type defined by P2.
    ///
    /// P2 values: 'A' = BLOB, 'B' = TEXT, 'C' = NUMERIC, 'D' = INTEGER,
    /// 'E' = REAL. A NULL value is not changed by this routine. It remains
    /// NULL.
    Cast {
        /// Register to cast
        src: Reg,
        /// Type affinity character
        affinity: Affinity,
    },

    /// Apply `affinities[n]` to register `start + n`, in place, the way a
    /// column with that affinity converts a value stored in it.
    ///
    /// Emitted with P2 = `affinities.len()` and the affinity string in P4.
    /// `affinities` must not be empty: [`finish`] rejects an empty list with
    /// [`Error::InvalidInsn`].
    ///
    /// [`finish`]: crate::ProgramBuilder::finish
    /// [`Error::InvalidInsn`]: crate::Error::InvalidInsn
    Affinity {
        /// First register
        start: Reg,
        /// One affinity per register, starting at `start`
        affinities: Vec<Affinity>,
    },

    /// If register P1 holds an integer convert it to a real value.
    ///
    /// This opcode is used when extracting information from a column that has
    /// REAL affinity. Such column values may still be stored as integers, for
    /// space efficiency, but after extraction we want them to have only a real
    /// value.
    RealAffinity {
        /// Register to convert
        src: Reg,
    },

    /// Jump to `target` if the type of column `column` of the cursor's
    /// current row is in `type_mask`: 0x01 INTEGER, 0x02 REAL, 0x04 TEXT,
    /// 0x08 BLOB, 0x10 NULL. Read the column with `Column` first (SQLite
    /// takes the type from the decoded row). A column past the end of the
    /// row is NULL, as `Column` reads it.
    ///
    /// SQLite cannot tell REAL from NULL here if the database holds a NaN;
    /// [`Insn::IsTypeReg`] on the value read into a register can.
    ///
    /// Emitted with P1 = `cursor`, P3 = `column`, P4 = NULL's type, P5 =
    /// `type_mask`.
    IsType {
        /// The cursor
        cursor: Cursor,
        /// Jump target
        target: Label,
        /// Column number (P3)
        column: i32,
        /// Types that jump (P5)
        type_mask: u16,
    },

    /// Jump to `target` if the type of the value in `src` is in
    /// `type_mask`: 0x01 INTEGER, 0x02 REAL, 0x04 TEXT, 0x08 BLOB, 0x10 NULL.
    ///
    /// Emitted as `IsType` with P1 = -1, P3 = `src`, P5 = `type_mask`.
    IsTypeReg {
        /// Register to test
        src: Reg,
        /// Jump target
        target: Label,
        /// Types that jump (P5)
        type_mask: u16,
    },

    /// Interpret the value in register P1 as a boolean value. Store that
    /// boolean in register P2.
    IsTrue {
        /// Source register
        src: Reg,
        /// Destination register
        dest: Reg,
        /// Value for NULL
        null_value: i32,
    },

    // =========================================================================
    // Blob and String Operations
    // =========================================================================
    /// Store the blob `value` in register `dest`.
    ///
    /// Emitted with P1 = `value.len()` and the bytes in P4. For a zero-filled
    /// blob (such as an empty bloom filter), pass `vec![0; n]`.
    Blob {
        /// The bytes, which may include NUL
        value: Vec<u8>,
        /// Destination register
        dest: Reg,
    },

    /// Store a string in register P2. Its byte length is P1 and its bytes are
    /// P4, so it may contain NUL bytes.
    String {
        /// The string to store (P4; its length in bytes is P1)
        value: String,
        /// Destination register (P2)
        dest: Reg,
    },

    /// Copy the value bound to parameter `param` (`Program::bind`) into
    /// register `dest`; NULL if none is bound. The program has as many
    /// parameters as the highest `param`. [`finish`] returns
    /// [`Error::InvalidInsn`] for a `param` outside 1..=32766 (SQLite's
    /// limit), which SQLite would read out of bounds.
    ///
    /// [`finish`]: crate::ProgramBuilder::finish
    /// [`Error::InvalidInsn`]: crate::Error::InvalidInsn
    Variable {
        /// Parameter number, 1..=32766
        param: i32,
        /// Destination register
        dest: Reg,
    },

    // =========================================================================
    // Null Operations
    // =========================================================================
    /// Set register P1 to have the value NULL as seen by the MakeRecord
    /// instruction, but do not free any string or blob memory associated with
    /// the register, so that if the value was a string or blob that was
    /// previously copied, the copy will still work.
    SoftNull {
        /// Register to set
        dest: Reg,
    },

    /// If register P1 contains an integer, set register P2 to NULL. Otherwise,
    /// set register P2 to the same value as register P1.
    ///
    /// If P3 is greater than zero, then also check register P3. If the content
    /// of register P3 is NULL, then set register P2 to NULL and continue
    /// immediately to the next opcode.
    ZeroOrNull {
        /// Source register
        src: Reg,
        /// Destination register
        dest: Reg,
        /// Optional NULL check register
        null_check: Reg,
    },

    /// Set all columns of the cursor P1 to be NULL values.
    NullRow {
        /// Cursor number
        cursor: Cursor,
    },

    // =========================================================================
    // Subroutine Operations
    // =========================================================================
    /// Mark the beginning of a subroutine that can be entered in-line or
    /// called with `Gosub`: set the return register to NULL.
    ///
    /// End the subroutine with a `Return` on the same register. Entered
    /// in-line, the register holds no address and the `Return` falls through;
    /// called with `Gosub`, it returns. A `Gosub` must target the instruction
    /// *after* `BeginSubrtn` (as SQLite's code generator does): entering at
    /// the `BeginSubrtn` itself clears the return address.
    BeginSubrtn {
        /// Return address register, set to NULL (P2)
        return_reg: Reg,
    },

    // =========================================================================
    // Seek and Search Operations
    // =========================================================================
    /// If P4==0 then register P3 holds a blob constructed by MakeRecord. If
    /// P4>0 then register P3 is the first of P4 registers that form an
    /// unpacked record.
    ///
    /// Cursor P1 is on an index btree. If the record identified by P3 and P4 is
    /// a prefix of any entry in P1 then a jump is made to P2.
    Found {
        /// Cursor number
        cursor: Cursor,
        /// Jump target if found
        target: Label,
        /// Key register
        key: Reg,
        /// Number of key fields (0 = blob)
        num_fields: i32,
    },

    /// If P4==0 then register P3 holds a blob constructed by MakeRecord. If
    /// P4>0 then register P3 is the first of P4 registers that form an
    /// unpacked record.
    ///
    /// Cursor P1 is on an index btree. If the record identified by P3 and P4 is
    /// not the prefix of any entry in P1 then a jump is made to P2.
    NotFound {
        /// Cursor number
        cursor: Cursor,
        /// Jump target if not found
        target: Label,
        /// Key register
        key: Reg,
        /// Number of key fields (0 = blob)
        num_fields: i32,
    },

    /// P1 is the index of a cursor open on an SQL table btree (with integer
    /// keys). P3 is an integer rowid. If P1 does not contain a record with
    /// rowid P3 then jump immediately to P2.
    NotExists {
        /// Cursor number
        cursor: Cursor,
        /// Jump target if not exists
        target: Label,
        /// Rowid register
        rowid: Reg,
    },

    /// If P4==0 then register P3 holds a blob constructed by MakeRecord. If
    /// P4>0 then register P3 is the first of P4 registers that form an
    /// unpacked record.
    ///
    /// Cursor P1 is on an index btree. If the record identified by P3 and P4
    /// contains any NULL value, jump to P2 (a key with a NULL never
    /// conflicts). Otherwise, like `NotFound`: jump to P2 if the key is not
    /// the prefix of any entry in P1, and fall through if it is.
    NoConflict {
        /// Cursor number
        cursor: Cursor,
        /// Jump target
        target: Label,
        /// Key register
        key: Reg,
        /// Number of key fields
        num_fields: i32,
    },

    /// This opcode is similar to NotFound with the following differences:
    ///
    /// 1. The cursor P1 is always a covering index cursor 2. If the cursor is
    ///    positioned to a row that matches the key, control falls through
    IfNoHope {
        /// Cursor number
        cursor: Cursor,
        /// Jump target
        target: Label,
        /// Key register
        key: Reg,
        /// Number of key fields
        num_fields: i32,
    },

    /// If all columns in the current row of cursor P1 are NULL, then set
    /// register P3 to NULL and jump to P2. Otherwise, continue with the next
    /// instruction.
    IfNullRow {
        /// Cursor number
        cursor: Cursor,
        /// Jump target
        target: Label,
        /// Register to set to NULL
        dest: Reg,
    },

    // =========================================================================
    // Index Comparison Operations
    // =========================================================================
    /// The P4 register values beginning with P3 form an unpacked index key that
    /// omits the PRIMARY KEY. Compare this key value against the index that P1
    /// is currently pointing to, ignoring the PRIMARY KEY.
    ///
    /// If the P1 index entry is greater than or equal to the key value then
    /// jump to P2. Otherwise fall through to the next instruction.
    IdxGE {
        /// Cursor number
        cursor: Cursor,
        /// Jump target
        target: Label,
        /// First key register
        key: Reg,
        /// Number of key fields
        num_fields: i32,
    },

    /// The P4 register values beginning with P3 form an unpacked index key that
    /// omits the PRIMARY KEY. Compare this key value against the index that P1
    /// is currently pointing to, ignoring the PRIMARY KEY.
    ///
    /// If the P1 index entry is greater than the key value then jump to P2.
    /// Otherwise fall through to the next instruction.
    IdxGT {
        /// Cursor number
        cursor: Cursor,
        /// Jump target
        target: Label,
        /// First key register
        key: Reg,
        /// Number of key fields
        num_fields: i32,
    },

    /// The P4 register values beginning with P3 form an unpacked index key that
    /// omits the PRIMARY KEY. Compare this key value against the index that P1
    /// is currently pointing to, ignoring the PRIMARY KEY.
    ///
    /// If the P1 index entry is less than or equal to the key value then jump
    /// to P2. Otherwise fall through to the next instruction.
    IdxLE {
        /// Cursor number
        cursor: Cursor,
        /// Jump target
        target: Label,
        /// First key register
        key: Reg,
        /// Number of key fields
        num_fields: i32,
    },

    /// The P4 register values beginning with P3 form an unpacked index key that
    /// omits the PRIMARY KEY. Compare this key value against the index that P1
    /// is currently pointing to, ignoring the PRIMARY KEY.
    ///
    /// If the P1 index entry is less than the key value then jump to P2.
    /// Otherwise fall through to the next instruction.
    IdxLT {
        /// Cursor number
        cursor: Cursor,
        /// Jump target
        target: Label,
        /// First key register
        key: Reg,
        /// Number of key fields
        num_fields: i32,
    },

    // =========================================================================
    // Advanced Cursor Operations
    // =========================================================================
    /// Return in register P2 the next available pseudo-rowid for cursor P1.
    Sequence {
        /// Cursor number
        cursor: Cursor,
        /// Destination register
        dest: Reg,
    },

    /// P1 is a sorter cursor. If the sequence counter is currently zero, jump
    /// to P2. Regardless, increment the sequence counter.
    SequenceTest {
        /// Cursor number
        cursor: Cursor,
        /// Jump target
        target: Label,
    },

    /// Write into register P2 the complete row content for the current row of
    /// cursor P1.
    RowData {
        /// Cursor number
        cursor: Cursor,
        /// Destination register
        dest: Reg,
    },

    /// P1 is an open index cursor and P3 is a cursor on the corresponding
    /// table. This opcode does a deferred seek of the P3 table cursor to the
    /// row that corresponds to the current row of P1.
    DeferredSeek {
        /// Index cursor
        cursor: Cursor,
        /// Table cursor
        table_cursor: Cursor,
    },

    /// If a deferred seek is pending on cursor P1, complete that seek now.
    FinishSeek {
        /// Cursor number
        cursor: Cursor,
    },

    /// Position cursor P1 at the end of the btree for the purpose of appending
    /// a new entry onto the btree.
    SeekEnd {
        /// Cursor number
        cursor: Cursor,
    },

    /// Increase or decrease the seekHit value for cursor P1 by P2.
    SeekHit {
        /// Cursor number
        cursor: Cursor,
        /// Adjustment value
        adjustment: i32,
        /// New low value
        low: i32,
    },

    /// An optimization for a loop that looks up ascending keys in an index
    /// (`x IN (...)`): before the `SeekGE` that must follow it, try stepping
    /// the cursor forward up to `steps` entries instead of seeking. Results
    /// are the same as without it. The pattern is:
    ///
    /// ```text
    /// SeekScan { steps, target: found }
    /// SeekGE   { cursor, target: miss, key, num_fields }
    /// IdxGT    { cursor, target: miss, key, num_fields }
    /// found:   (the cursor is on an entry matching the key)
    /// ```
    ///
    /// If the cursor already matches the key, it jumps to `target` (past the
    /// `IdxGT`); if it is past the key, it jumps to the `SeekGE`'s target;
    /// otherwise the `SeekGE` runs. Keys must ascend from one lookup to the
    /// next, or a key behind the cursor is reported missing.
    ///
    /// SQLite reads the next instruction as the `SeekGE`, so [`finish`]
    /// returns [`Error::InvalidInsn`] unless it is a `SeekGE` on a cursor
    /// opened with a `KeyInfo` (`OpenEphemeralIndex`, `OpenAutoindex`).
    ///
    /// Emitted with P1 = `steps`, P2 = `target`, P5 = 0.
    ///
    /// [`finish`]: crate::ProgramBuilder::finish
    /// [`Error::InvalidInsn`]: crate::Error::InvalidInsn
    SeekScan {
        /// How many entries to step before falling back to the seek
        steps: i32,
        /// Where to jump when the cursor matches the key: past the `IdxGT`
        target: Label,
    },

    /// This opcode provides a hint to the cursor. P1 is the cursor number. P4
    /// is a bit vector that describes the cursor columns that are actually
    /// used.
    ColumnsUsed {
        /// Cursor number
        cursor: Cursor,
    },

    /// Open a new cursor P1 to the same table/index that cursor P2 is currently
    /// pointing to.
    OpenDup {
        /// New cursor number
        cursor: Cursor,
        /// Existing cursor to duplicate
        orig_cursor: Cursor,
    },

    /// Like [`Insn::OpenEphemeralIndex`]: open cursor `cursor` on a new,
    /// empty transient index ordered by `key_info` (SQLite uses this opcode
    /// for automatic indexes). P2 = `key_info.num_columns()`, P4 the KeyInfo.
    OpenAutoindex {
        /// Cursor number
        cursor: Cursor,
        /// How entries are ordered
        key_info: KeyInfo,
    },

    /// Open a new cursor that points to a fake table that contains a single row
    /// of data. The content of that one row is the content of memory register
    /// P2.
    OpenPseudo {
        /// Cursor number
        cursor: Cursor,
        /// Content register
        content: Reg,
        /// Number of columns
        num_columns: i32,
    },

    /// Copy the current record from cursor P1 into register P2.
    RowCell {
        /// Cursor number
        cursor: Cursor,
        /// Destination register
        dest: Reg,
    },

    // =========================================================================
    // Sorter Operations
    // =========================================================================
    /// Open sorter cursor `cursor`, which sorts the records inserted with
    /// `SorterInsert` by `key_info` (an external merge sort, so it handles
    /// more rows than fit in memory). After `SorterSort`, read them in order
    /// with `SorterData` and `SorterNext`.
    ///
    /// Emitted with P2 = `key_info.num_columns()` and the KeyInfo in P4.
    SorterOpen {
        /// Cursor number
        cursor: Cursor,
        /// How records are ordered
        key_info: KeyInfo,
    },

    /// After all records have been inserted into a sorter cursor, invoke this
    /// opcode to actually perform the sort.
    SorterSort {
        /// Cursor number
        cursor: Cursor,
        /// Jump target if empty
        target: Label,
    },

    /// This opcode does exactly the same thing as SorterSort, except for the
    /// name. It exists because sometimes the Sort opcode appears naturally in
    /// code generated for statements that require a sort.
    Sort {
        /// Cursor number
        cursor: Cursor,
        /// Jump target if empty
        target: Label,
    },

    /// Advance the sorter cursor P1 to the next entry. Jump to P2 if there are
    /// no more entries.
    SorterNext {
        /// Cursor number
        cursor: Cursor,
        /// Jump target for next entry
        target: Label,
    },

    /// Write the current sorter record into register `dest`, then clear the
    /// column cache of `pseudo_cursor`: the `OpenPseudo` cursor that reads
    /// `dest`, so its next `Column` decodes the new record.
    ///
    /// SQLite clears the cache of cursor P3 unconditionally, so P3 must be
    /// an open cursor; with `None` it is the sorter itself.
    SorterData {
        /// Cursor number
        cursor: Cursor,
        /// Destination register
        dest: Reg,
        /// The pseudo cursor reading `dest`, if any (P3)
        pseudo_cursor: Option<Cursor>,
    },

    /// Write the P3 value into the sorter at cursor P1.
    SorterInsert {
        /// Cursor number
        cursor: Cursor,
        /// Key register
        key: Reg,
    },

    /// Compare the first `num_fields` fields of the record in register `key`
    /// (made by `MakeRecord`) with the sorter's current record. Jump to
    /// `target` if they differ, or if the sorter record has a NULL in one of
    /// those fields (NULLs are never equal here); fall through if equal.
    ///
    /// SQLite remembers `num_fields` from the first `SorterCompare` on a
    /// cursor, so every `SorterCompare` on the same cursor must use the same
    /// value, at most the KeyInfo's `num_columns()`.
    SorterCompare {
        /// Cursor number
        cursor: Cursor,
        /// Jump target
        target: Label,
        /// Key register
        key: Reg,
        /// Number of fields compared (P4)
        num_fields: i32,
    },

    /// Delete all contents from the sorter at cursor P1.
    ResetSorter {
        /// Cursor number
        cursor: Cursor,
    },

    // =========================================================================
    // Foreign Key Operations
    // =========================================================================
    /// Invoke the foreign key check and return an error if there are any
    /// outstanding foreign key constraint violations.
    FkCheck,

    /// Increment a "constraint counter" by P2 (P2 may be negative or positive).
    /// If P1 is non-zero, the database constraint counter is incremented
    /// (deferred foreign key constraints). Otherwise, if P1 is zero, the
    /// statement counter is incremented (immediate foreign key constraints).
    FkCounter {
        /// Counter type (0=statement, non-zero=database)
        counter_type: i32,
        /// Amount to add
        amount: i32,
    },

    /// This opcode tests if a foreign key constraint-counter is currently zero.
    /// If so, jump to instruction P2. Otherwise, fall through to the next
    /// instruction.
    ///
    /// If P1 is non-zero, then the jump is taken if the database constraint
    /// counter is zero (the one incremented by deferred constraints). If P1 is
    /// zero, the jump is taken if the statement constraint counter is zero.
    FkIfZero {
        /// Counter type (0=statement, non-zero=database)
        counter_type: i32,
        /// Jump target
        target: Label,
    },

    // =========================================================================
    // Transaction and Savepoint Operations
    // =========================================================================
    /// Begin a transaction on database P1 if a transaction is not already
    /// active. If P2 is non-zero, then a write-transaction is started.
    Transaction {
        /// Database index
        db_num: i32,
        /// 0=read, non-zero=write
        write: i32,
    },

    /// Set the database auto-commit flag to P1 (1 or 0). If P2 is non-zero,
    /// roll back any currently active transaction.
    AutoCommit {
        /// Auto-commit flag (0 or 1)
        auto_commit: i32,
        /// Rollback flag
        rollback: i32,
    },

    /// Checkpoint database P1.
    Checkpoint {
        /// Database index
        db_num: i32,
        /// Checkpoint mode
        mode: i32,
    },

    /// Change the journal mode of database P1 to P3, and write the resulting
    /// journal mode, as text ("memory", "wal", ...), into register P2.
    ///
    /// P3 is one of SQLite's `PAGER_JOURNALMODE_*` values: -1 only queries
    /// the current mode, 0 is DELETE, 1 PERSIST, 2 OFF, 3 TRUNCATE, 4 MEMORY
    /// and 5 WAL.
    JournalMode {
        /// Database index
        db_num: i32,
        /// Register that receives the resulting journal mode (P2)
        dest: Reg,
        /// The journal mode to set, or -1 to only query it (P3)
        mode: i32,
    },

    /// Run a complete VACUUM operation on the database.
    Vacuum {
        /// Database index
        db_num: i32,
    },

    // =========================================================================
    // Database Schema Operations
    // =========================================================================
    /// Allocate a new table in the main database if P1==0 or in the auxiliary
    /// database if P1==1 or in the temp database if P1==2.
    CreateBtree {
        /// Database index
        db_num: i32,
        /// Destination register for root page
        dest: Reg,
        /// Flags
        flags: i32,
    },

    /// Load the data for the ANALYZE results for database P1.
    LoadAnalysis {
        /// Database index
        db_num: i32,
    },

    /// Delete all information from the database table or index named P4.
    Destroy {
        /// Root page number
        root_page: i32,
        /// Database index
        db_num: i32,
    },

    /// Delete all records from the table identified by P1.
    Clear {
        /// Root page number
        root_page: i32,
        /// Database index
        db_num: i32,
        /// Reset rowid flag
        reset_rowid: i32,
    },

    // =========================================================================
    // Cookie Operations
    // =========================================================================
    /// Read cookie number P3 from database P1 and write it into register P2.
    ReadCookie {
        /// Database index
        db_num: i32,
        /// Destination register
        dest: Reg,
        /// Cookie number
        cookie: i32,
    },

    /// Write P3 into cookie number P2 of database P1.
    SetCookie {
        /// Database index
        db_num: i32,
        /// Cookie number
        cookie: i32,
        /// Value register
        value: i32,
    },

    // =========================================================================
    // Count and Statistics Operations
    // =========================================================================
    /// Store the number of entries (an integer value) in the table or index
    /// opened by cursor P1 in register P2.
    Count {
        /// Cursor number
        cursor: Cursor,
        /// Destination register
        dest: Reg,
    },

    /// Store the maximum number of pages in register P2, or the new max if P3
    /// is positive.
    MaxPgcnt {
        /// Database index
        db_num: i32,
        /// Destination register
        dest: Reg,
        /// New maximum (if positive)
        new_max: i32,
    },

    /// Store the total number of pages in database P1 into register P2.
    Pagecount {
        /// Database index
        db_num: i32,
        /// Destination register
        dest: Reg,
    },

    // =========================================================================
    // Virtual Table Operations
    // =========================================================================
    /// Call the xBegin method for a virtual table.
    ///
    /// P4 may be a pointer to an sqlite3_vtab structure. If so, call the
    /// xBegin method for that table. Also, whether or not P4 is set, check
    /// that this is not being called from within a callback to a virtual
    /// table xSync() method. If it is, the error code will be set to
    /// SQLITE_LOCKED.
    VBegin,

    // =========================================================================
    // Miscellaneous
    // =========================================================================
    /// Do nothing. Continue downward to the next opcode.
    Noop,

    /// This is the same as Noop during normal query execution. The purpose of
    /// this opcode is to hold information about the query plan for the purpose
    /// of EXPLAIN QUERY PLAN output.
    ///
    /// The P4 value is human-readable text that describes the query plan
    /// element. Something like "SCAN t1" or "SEARCH t2 USING INDEX t2x1".
    ///
    /// The P1 value is the ID of the current element and P2 is the parent
    /// element for the case of nested query plan elements. If P2 is zero then
    /// this element is a top-level element.
    ///
    /// For loop elements, P3 is the estimated code of each invocation of this
    /// element.
    ///
    /// As with all opcodes, the meanings of the parameters for Explain are
    /// subject to change from one release to the next. Applications should not
    /// attempt to interpret or use any of the information contained in the
    /// Explain opcode. The information provided by this opcode is intended for
    /// testing and debugging use only.
    Explain,

    // =========================================================================
    // Subtype Operations
    // =========================================================================
    /// Clear the subtype from register P1.
    ///
    /// This opcode clears the MEM_Subtype flag from the value in register P1.
    ClrSubtype {
        /// Register to clear subtype from
        src: Reg,
    },

    /// Get the subtype from register P1 and store it in register P2.
    ///
    /// Extract the subtype value from register P1 and write that subtype
    /// into register P2. If P1 has no subtype, then P2 gets a NULL.
    GetSubtype {
        /// Source register
        src: Reg,
        /// Destination register
        dest: Reg,
    },

    /// Set the subtype of register P2 to the integer from register P1.
    ///
    /// Set the subtype value of register P2 to the integer from register P1.
    /// If P1 is NULL, clear the subtype from P2.
    SetSubtype {
        /// Register containing subtype value
        src: Reg,
        /// Register to set subtype on
        dest: Reg,
    },

    // =========================================================================
    // Cursor Locking
    // =========================================================================
    /// Lock the btree to which cursor P1 is pointing.
    ///
    /// Lock the btree so that it cannot be written by another cursor.
    CursorLock {
        /// Cursor number
        cursor: Cursor,
    },

    /// Unlock the btree to which cursor P1 is pointing.
    ///
    /// Unlock the btree so that it can be written by other cursors.
    CursorUnlock {
        /// Cursor number
        cursor: Cursor,
    },

    // =========================================================================
    // Statement Control
    // =========================================================================
    /// Cause precompiled statements to expire.
    ///
    /// When an expired statement is executed using sqlite3_step() it will either
    /// automatically reprepare itself (if it was originally created using
    /// sqlite3_prepare_v2()) or it will fail with SQLITE_SCHEMA.
    ///
    /// If P1 is 0, then all SQL statements become expired. If P1 is non-zero,
    /// then only the currently executing statement is expired.
    ///
    /// If P2 is 0, then SQL statements are expired immediately. If P2 is 1,
    /// then running SQL statements are allowed to continue to run to completion.
    Expire {
        /// If 1, expire only current statement; if 0, expire all
        current_only: i32,
        /// If 1, allow running statements to complete; if 0, expire immediately
        deferred: i32,
    },

    /// Reset the change counter.
    ///
    /// Copy the current change count to the database handle change counter
    /// (returned by sqlite3_changes()) then reset the VDBE's change counter
    /// to zero.
    ResetCount,

    // =========================================================================
    // Vacuum Operations
    // =========================================================================
    /// Perform a single step of the incremental vacuum procedure on database P1.
    ///
    /// If the vacuum has finished, jump to instruction P2. Otherwise, fall
    /// through to the next instruction.
    IncrVacuum {
        /// Database number
        db_num: i32,
        /// Jump target when done
        target: Label,
    },

    // =========================================================================
    // Size Estimation
    // =========================================================================
    /// Jump if table size estimate is between bounds.
    ///
    /// Let N be the approximate number of rows in the table or index with
    /// cursor P1 and let X be 10*log2(N) if N is positive or -1 if N is zero.
    ///
    /// Jump to P2 if X is between P3 (lower) and P4 (upper), inclusive.
    IfSizeBetween {
        /// Cursor number
        cursor: Cursor,
        /// Jump target if size is in range
        target: Label,
        /// Lower bound (log estimate)
        lower: i32,
        /// Upper bound (log estimate, stored in P4)
        upper: i32,
    },

    /// Jump if table is empty.
    ///
    /// Check to see if the b-tree table that cursor P1 references is empty
    /// and jump to P2 if it is.
    IfEmpty {
        /// Cursor number
        cursor: Cursor,
        /// Jump target if table is empty
        target: Label,
    },

    // =========================================================================
    // Debug/Tracing
    // =========================================================================
    /// Verify that an Abort can happen (debug only).
    ///
    /// Assert if an Abort at this point might cause database corruption.
    /// This opcode only appears in debugging builds.
    Abortable,

    /// Trace opcode for debugging.
    ///
    /// Write a trace message. The P4 argument is a text string that is output
    /// along with other trace information.
    Trace,

    // =========================================================================
    // Memory Operations
    // =========================================================================
    /// Set register P1 to the maximum of P1 and P2.
    ///
    /// Register P1 must contain an integer. Compare the value in P1 with the
    /// value in P2. If P2 is greater, then copy P2 into P1.
    ///
    /// This instruction throws an error if the memory cell is not initially
    /// an integer.
    MemMax {
        /// Accumulator register
        accum: Reg,
        /// Value register
        value: Reg,
    },

    /// Compute LIMIT + OFFSET.
    ///
    /// If LIMIT (P1) is less than or equal to zero, set P2 to -1 (infinite).
    /// Otherwise compute LIMIT + OFFSET and store in P2. If the sum overflows,
    /// also set P2 to -1.
    OffsetLimit {
        /// LIMIT register
        limit: Reg,
        /// Destination register
        dest: Reg,
        /// OFFSET register
        offset: Reg,
    },

    /// Release registers from service (debug only).
    ///
    /// Release P2 registers starting at P1. Any content in those registers
    /// is unreliable after this opcode completes.
    ///
    /// P3 is a bitmask of registers to preserve (bit i set = preserve P1+i).
    /// P5 flags cause released registers to be set to MEM_Undefined.
    ReleaseReg {
        /// Start register
        start: Reg,
        /// Number of registers
        count: i32,
        /// Preserve mask
        mask: i32,
        /// Flags
        flags: u16,
    },

    // =========================================================================
    // RowSet Operations
    // =========================================================================
    /// Add an integer to a RowSet.
    ///
    /// Insert the integer value held in register P2 into a RowSet object
    /// held in register P1. If P1 does not contain a RowSet, create one.
    RowSetAdd {
        /// RowSet register
        rowset: Reg,
        /// Integer value register
        value: Reg,
    },

    /// Read a value from a RowSet.
    ///
    /// Extract the smallest value from the RowSet in P1 and put it in P3.
    /// If the RowSet is empty, leave P3 unchanged and jump to P2.
    RowSetRead {
        /// RowSet register
        rowset: Reg,
        /// Jump target if empty
        target: Label,
        /// Destination register
        dest: Reg,
    },

    /// Test if a value is in a RowSet, and insert it.
    ///
    /// If the RowSet in r\[P1\] contains the integer in r\[P3\], jump to P2.
    /// Otherwise insert the integer and continue.
    ///
    /// Values are inserted in sets (phases), each identified by its P4
    /// (`set_num`): the first set must use 0, later sets distinct positive
    /// numbers, and the final set may use -1. Within a set, values must be
    /// distinct. With 0 the value is only inserted (nothing can be found
    /// yet); with -1 it is only tested; a value is found if it was inserted
    /// as part of an earlier set.
    RowSetTest {
        /// RowSet register (P1)
        rowset: Reg,
        /// Jump target if found (P2)
        target: Label,
        /// Register holding the integer value (P3)
        value: Reg,
        /// Set number (P4): 0 for the first set, then positive, -1 for the last
        set_num: i32,
    },

    // =========================================================================
    // Bloom Filter Operations
    // =========================================================================
    /// Add a key to a bloom filter.
    ///
    /// Compute a hash on the P4 registers starting with r\[P3\] and add that
    /// hash to the bloom filter contained in r\[P1\].
    FilterAdd {
        /// Register holding the bloom filter (a blob, e.g. from `Blob`) (P1)
        filter: Reg,
        /// First key register (P3)
        key_start: Reg,
        /// Number of key registers (P4)
        key_count: i32,
    },

    /// Check if a key might be in a bloom filter.
    ///
    /// Compute a hash on the key in the P4 registers starting with r\[P3\].
    /// Check if that hash is in the bloom filter in P1. If not present,
    /// jump to P2. Otherwise fall through.
    ///
    /// False positives are possible (the jump is not taken for a key that
    /// was never added); false negatives are not.
    Filter {
        /// Register holding the bloom filter (a blob, e.g. from `Blob`) (P1)
        filter: Reg,
        /// Jump target if the key is definitely not in the filter (P2)
        target: Label,
        /// First key register (P3)
        key_start: Reg,
        /// Number of key registers (P4)
        key_count: i32,
    },

    // =========================================================================
    // Comparison Operations
    // =========================================================================
    /// Jump if the previous comparison was equal.
    ///
    /// This opcode must immediately follow an OP_Lt or OP_Gt comparison.
    /// If the comparison resulted in equality, jump to P2.
    ElseEq {
        /// Jump target if equal
        target: Label,
    },

    /// Set the permutation used by the next Compare opcode.
    ///
    /// The permutation is stored in P4 as an integer array. The first integer
    /// in the array is the length, and does not become part of the permutation.
    ///
    /// This opcode must immediately precede a Compare opcode that has the
    /// OPFLAG_PERMUTE bit set in P5.
    ///
    /// Note: P4 must be set separately as it requires a P4_INTARRAY pointer.
    Permutation,

    /// Compare registers `lhs..lhs+n` with `rhs..rhs+n`, where n is the
    /// number of key fields in `key_info`, field by field in its order
    /// (collation, ASC/DESC), and save the result for the `Jump` that must
    /// follow. NULLs compare equal to each other and less than anything else.
    ///
    /// Emitted with P3 = n and the KeyInfo in P4.
    Compare {
        /// First register of the left vector
        lhs: Reg,
        /// First register of the right vector
        rhs: Reg,
        /// How the vectors compare
        key_info: KeyInfo,
    },

    // =========================================================================
    // Collation and Sorting
    // =========================================================================
    /// Set the collating sequence for the `Function` or `AggStep` right
    /// after it (`min`, `max` and other functions that compare text read
    /// it). If `dest` is non-zero, register `dest` is set to 0, and a
    /// `min`/`max` step sets it to 1 when the row does not change the result.
    CollSeq {
        /// Register set to 0 (0 if unused)
        dest: Option<Reg>,
        /// The collating sequence (P4)
        collation: Collation,
    },

    // =========================================================================
    // Cursor Operations (Advanced)
    // =========================================================================
    /// Like [`Insn::OpenReadIndex`], but if `cursor` is already open on the
    /// index at `root_page`, only reset it instead of reopening.
    ///
    /// Emitted with P2 = `root_page`, P3 = `db_num`, P4 the KeyInfo.
    ReopenIdx {
        /// Cursor number
        cursor: Cursor,
        /// Root page of the index
        root_page: i32,
        /// Database index (0=main, 1=temp)
        db_num: i32,
        /// How the index orders its entries (its columns, then the rowid)
        key_info: KeyInfo,
    },

    /// Provide a hint to the cursor about expected access patterns.
    ///
    /// P1 is a cursor. P4 is an expression tree (Expr pointer) that
    /// describes the expected range of keys to be accessed.
    ///
    /// Note: P4 (Expr pointer) must be set separately. Requires
    /// SQLITE_ENABLE_CURSOR_HINTS compile flag.
    CursorHint {
        /// Cursor number
        cursor: Cursor,
    },

    // =========================================================================
    // Table Locking (Shared Cache)
    // =========================================================================
    /// Obtain a lock on a table.
    ///
    /// P1 is the database index. P2 is the root page of the table.
    /// P3 is 1 for a write lock, 0 for a read lock.
    /// P4 is the table name (for error messages).
    ///
    /// This is only used with shared-cache mode.
    TableLock {
        /// Database index
        db_num: i32,
        /// Root page of the table
        root: i32,
        /// 1 for write lock, 0 for read lock
        write: i32,
    },

    // =========================================================================
    // Integrity Check
    // =========================================================================
    // =========================================================================
    // Triggers and Subprograms
    // =========================================================================
    // =========================================================================
    // Raw Opcode - For opcodes not yet wrapped
    // =========================================================================
    /// Raw opcode for advanced use
    ///
    /// Use this for opcodes that don't have a dedicated variant yet.
    Raw {
        /// The raw opcode value
        opcode: RawOpcode,
        /// P1 operand
        p1: i32,
        /// P2 operand
        p2: i32,
        /// P3 operand
        p3: i32,
        /// P4 operand
        p4: P4,
        /// P5 operand
        p5: u16,
    },
}

impl Insn {
    /// Get the raw opcode value for this instruction
    pub fn raw_opcode(&self) -> u8 {
        match self {
            Insn::Integer { .. } => RawOpcode::Integer as u8,
            Insn::Int64 { .. } => RawOpcode::Int64 as u8,
            Insn::Real { .. } => RawOpcode::Real as u8,
            Insn::String8 { .. } => RawOpcode::String8 as u8,
            Insn::Null { .. } => RawOpcode::Null as u8,

            Insn::Add { .. } => RawOpcode::Add as u8,
            Insn::Subtract { .. } => RawOpcode::Subtract as u8,
            Insn::Multiply { .. } => RawOpcode::Multiply as u8,
            Insn::Divide { .. } => RawOpcode::Divide as u8,
            Insn::Remainder { .. } => RawOpcode::Remainder as u8,
            Insn::Concat { .. } => RawOpcode::Concat as u8,

            Insn::BitAnd { .. } => RawOpcode::BitAnd as u8,
            Insn::BitOr { .. } => RawOpcode::BitOr as u8,
            Insn::ShiftLeft { .. } => RawOpcode::ShiftLeft as u8,
            Insn::ShiftRight { .. } => RawOpcode::ShiftRight as u8,
            Insn::BitNot { .. } => RawOpcode::BitNot as u8,

            Insn::Not { .. } => RawOpcode::Not as u8,
            Insn::AddImm { .. } => RawOpcode::AddImm as u8,

            Insn::Copy { .. } => RawOpcode::Copy as u8,
            Insn::SCopy { .. } => RawOpcode::SCopy as u8,
            Insn::Move { .. } => RawOpcode::Move as u8,
            Insn::IntCopy { .. } => RawOpcode::IntCopy as u8,

            Insn::Halt | Insn::HaltWithError { .. } | Insn::HaltWithMessage { .. } => {
                RawOpcode::Halt as u8
            }
            Insn::HaltIfNull { .. } => RawOpcode::HaltIfNull as u8,
            Insn::Goto { .. } => RawOpcode::Goto as u8,
            Insn::Gosub { .. } => RawOpcode::Gosub as u8,
            Insn::Return { .. } => RawOpcode::Return as u8,
            Insn::If { .. } => RawOpcode::If as u8,
            Insn::IfNot { .. } => RawOpcode::IfNot as u8,
            Insn::IsNull { .. } => RawOpcode::IsNull as u8,
            Insn::NotNull { .. } => RawOpcode::NotNull as u8,
            Insn::Once { .. } => RawOpcode::Once as u8,
            Insn::Jump { .. } => RawOpcode::Jump as u8,

            Insn::Eq { .. } => RawOpcode::Eq as u8,
            Insn::Ne { .. } => RawOpcode::Ne as u8,
            Insn::Lt { .. } => RawOpcode::Lt as u8,
            Insn::Le { .. } => RawOpcode::Le as u8,
            Insn::Gt { .. } => RawOpcode::Gt as u8,
            Insn::Ge { .. } => RawOpcode::Ge as u8,

            Insn::IfPos { .. } => RawOpcode::IfPos as u8,
            Insn::IfNotZero { .. } => RawOpcode::IfNotZero as u8,
            Insn::DecrJumpZero { .. } => RawOpcode::DecrJumpZero as u8,
            Insn::MustBeInt { .. } => RawOpcode::MustBeInt as u8,

            Insn::ResultRow { .. } => RawOpcode::ResultRow as u8,

            Insn::OpenRead { .. } => RawOpcode::OpenRead as u8,
            Insn::OpenWrite { .. } => RawOpcode::OpenWrite as u8,
            Insn::OpenReadIndex { .. } => RawOpcode::OpenRead as u8,
            Insn::OpenWriteIndex { .. } => RawOpcode::OpenWrite as u8,
            Insn::OpenEphemeral { .. } => RawOpcode::OpenEphemeral as u8,
            Insn::OpenEphemeralIndex { .. } => RawOpcode::OpenEphemeral as u8,
            Insn::Close { .. } => RawOpcode::Close as u8,
            Insn::Rewind { .. } => RawOpcode::Rewind as u8,
            Insn::Next { .. } => RawOpcode::Next as u8,
            Insn::Prev { .. } => RawOpcode::Prev as u8,
            Insn::Last { .. } => RawOpcode::Last as u8,
            Insn::SeekGE { .. } => RawOpcode::SeekGE as u8,
            Insn::SeekGT { .. } => RawOpcode::SeekGT as u8,
            Insn::SeekLE { .. } => RawOpcode::SeekLE as u8,
            Insn::SeekLT { .. } => RawOpcode::SeekLT as u8,
            Insn::SeekRowid { .. } => RawOpcode::SeekRowid as u8,
            Insn::Column { .. } => RawOpcode::Column as u8,
            Insn::Rowid { .. } => RawOpcode::Rowid as u8,
            Insn::NewRowid { .. } => RawOpcode::NewRowid as u8,
            Insn::Insert { .. } => RawOpcode::Insert as u8,
            Insn::Delete { .. } => RawOpcode::Delete as u8,
            Insn::MakeRecord { .. } => RawOpcode::MakeRecord as u8,

            Insn::IdxInsert { .. } => RawOpcode::IdxInsert as u8,
            Insn::IdxDelete { .. } => RawOpcode::IdxDelete as u8,
            Insn::IdxRowid { .. } => RawOpcode::IdxRowid as u8,

            Insn::Init { .. } => RawOpcode::Init as u8,

            Insn::InitCoroutine { .. } => RawOpcode::InitCoroutine as u8,
            Insn::Yield { .. } => RawOpcode::Yield as u8,
            Insn::EndCoroutine { .. } => RawOpcode::EndCoroutine as u8,

            Insn::AggStep { .. } => RawOpcode::AggStep as u8,
            Insn::AggFinal { .. } => RawOpcode::AggFinal as u8,
            Insn::AggValue { .. } => RawOpcode::AggValue as u8,
            Insn::AggInverse { .. } => RawOpcode::AggInverse as u8,
            Insn::Function { .. } => RawOpcode::Function as u8,
            Insn::PureFunc { .. } => RawOpcode::PureFunc as u8,

            // Logical
            Insn::And { .. } => RawOpcode::And as u8,
            Insn::Or { .. } => RawOpcode::Or as u8,

            // Type operations
            Insn::Cast { .. } => RawOpcode::Cast as u8,
            Insn::Affinity { .. } => RawOpcode::Affinity as u8,
            Insn::RealAffinity { .. } => RawOpcode::RealAffinity as u8,
            Insn::IsType { .. } | Insn::IsTypeReg { .. } => RawOpcode::IsType as u8,
            Insn::IsTrue { .. } => RawOpcode::IsTrue as u8,

            // Blob/String
            Insn::Blob { .. } => RawOpcode::Blob as u8,
            Insn::String { .. } => RawOpcode::String as u8,
            Insn::Variable { .. } => RawOpcode::Variable as u8,

            // Null operations
            Insn::SoftNull { .. } => RawOpcode::SoftNull as u8,
            Insn::ZeroOrNull { .. } => RawOpcode::ZeroOrNull as u8,
            Insn::NullRow { .. } => RawOpcode::NullRow as u8,

            // Subroutines
            Insn::BeginSubrtn { .. } => RawOpcode::BeginSubrtn as u8,

            // Seek/Search
            Insn::Found { .. } => RawOpcode::Found as u8,
            Insn::NotFound { .. } => RawOpcode::NotFound as u8,
            Insn::NotExists { .. } => RawOpcode::NotExists as u8,
            Insn::NoConflict { .. } => RawOpcode::NoConflict as u8,
            Insn::IfNoHope { .. } => RawOpcode::IfNoHope as u8,
            Insn::IfNullRow { .. } => RawOpcode::IfNullRow as u8,

            // Index comparisons
            Insn::IdxGE { .. } => RawOpcode::IdxGE as u8,
            Insn::IdxGT { .. } => RawOpcode::IdxGT as u8,
            Insn::IdxLE { .. } => RawOpcode::IdxLE as u8,
            Insn::IdxLT { .. } => RawOpcode::IdxLT as u8,

            // Advanced cursor
            Insn::Sequence { .. } => RawOpcode::Sequence as u8,
            Insn::SequenceTest { .. } => RawOpcode::SequenceTest as u8,
            Insn::RowData { .. } => RawOpcode::RowData as u8,
            Insn::DeferredSeek { .. } => RawOpcode::DeferredSeek as u8,
            Insn::FinishSeek { .. } => RawOpcode::FinishSeek as u8,
            Insn::SeekEnd { .. } => RawOpcode::SeekEnd as u8,
            Insn::SeekHit { .. } => RawOpcode::SeekHit as u8,
            Insn::SeekScan { .. } => RawOpcode::SeekScan as u8,
            Insn::ColumnsUsed { .. } => RawOpcode::ColumnsUsed as u8,
            Insn::OpenDup { .. } => RawOpcode::OpenDup as u8,
            Insn::OpenAutoindex { .. } => RawOpcode::OpenAutoindex as u8,
            Insn::OpenPseudo { .. } => RawOpcode::OpenPseudo as u8,
            Insn::RowCell { .. } => RawOpcode::RowCell as u8,

            // Sorter
            Insn::SorterOpen { .. } => RawOpcode::SorterOpen as u8,
            Insn::SorterSort { .. } => RawOpcode::SorterSort as u8,
            Insn::Sort { .. } => RawOpcode::Sort as u8,
            Insn::SorterNext { .. } => RawOpcode::SorterNext as u8,
            Insn::SorterData { .. } => RawOpcode::SorterData as u8,
            Insn::SorterInsert { .. } => RawOpcode::SorterInsert as u8,
            Insn::SorterCompare { .. } => RawOpcode::SorterCompare as u8,
            Insn::ResetSorter { .. } => RawOpcode::ResetSorter as u8,

            // Foreign keys
            Insn::FkCheck => RawOpcode::FkCheck as u8,
            Insn::FkCounter { .. } => RawOpcode::FkCounter as u8,
            Insn::FkIfZero { .. } => RawOpcode::FkIfZero as u8,

            // Transactions
            Insn::Transaction { .. } => RawOpcode::Transaction as u8,
            Insn::AutoCommit { .. } => RawOpcode::AutoCommit as u8,
            Insn::Checkpoint { .. } => RawOpcode::Checkpoint as u8,
            Insn::JournalMode { .. } => RawOpcode::JournalMode as u8,
            Insn::Vacuum { .. } => RawOpcode::Vacuum as u8,

            // Schema
            Insn::CreateBtree { .. } => RawOpcode::CreateBtree as u8,
            Insn::LoadAnalysis { .. } => RawOpcode::LoadAnalysis as u8,
            Insn::Destroy { .. } => RawOpcode::Destroy as u8,
            Insn::Clear { .. } => RawOpcode::Clear as u8,

            // Cookies
            Insn::ReadCookie { .. } => RawOpcode::ReadCookie as u8,
            Insn::SetCookie { .. } => RawOpcode::SetCookie as u8,

            // Statistics
            Insn::Count { .. } => RawOpcode::Count as u8,
            Insn::MaxPgcnt { .. } => RawOpcode::MaxPgcnt as u8,
            Insn::Pagecount { .. } => RawOpcode::Pagecount as u8,

            // Virtual tables
            Insn::VBegin => RawOpcode::VBegin as u8,

            Insn::Noop => RawOpcode::Noop as u8,
            Insn::Explain => RawOpcode::Explain as u8,

            // Subtype operations
            Insn::ClrSubtype { .. } => RawOpcode::ClrSubtype as u8,
            Insn::GetSubtype { .. } => RawOpcode::GetSubtype as u8,
            Insn::SetSubtype { .. } => RawOpcode::SetSubtype as u8,

            // Cursor locking
            Insn::CursorLock { .. } => RawOpcode::CursorLock as u8,
            Insn::CursorUnlock { .. } => RawOpcode::CursorUnlock as u8,

            // Statement control
            Insn::Expire { .. } => RawOpcode::Expire as u8,
            Insn::ResetCount => RawOpcode::ResetCount as u8,

            // Vacuum
            Insn::IncrVacuum { .. } => RawOpcode::IncrVacuum as u8,

            // Size estimation
            Insn::IfSizeBetween { .. } => RawOpcode::IfSizeBetween as u8,
            Insn::IfEmpty { .. } => RawOpcode::IfEmpty as u8,

            // Debug/tracing
            Insn::Abortable => RawOpcode::Abortable as u8,
            Insn::Trace => RawOpcode::Trace as u8,

            // Memory operations
            Insn::MemMax { .. } => RawOpcode::MemMax as u8,
            Insn::OffsetLimit { .. } => RawOpcode::OffsetLimit as u8,
            Insn::ReleaseReg { .. } => RawOpcode::ReleaseReg as u8,

            // RowSet operations
            Insn::RowSetAdd { .. } => RawOpcode::RowSetAdd as u8,
            Insn::RowSetRead { .. } => RawOpcode::RowSetRead as u8,
            Insn::RowSetTest { .. } => RawOpcode::RowSetTest as u8,

            // Bloom filter operations
            Insn::FilterAdd { .. } => RawOpcode::FilterAdd as u8,
            Insn::Filter { .. } => RawOpcode::Filter as u8,

            // Comparison
            Insn::ElseEq { .. } => RawOpcode::ElseEq as u8,

            // Advanced comparison
            Insn::Permutation => RawOpcode::Permutation as u8,
            Insn::Compare { .. } => RawOpcode::Compare as u8,

            // Collation
            Insn::CollSeq { .. } => RawOpcode::CollSeq as u8,

            // Advanced cursor
            Insn::ReopenIdx { .. } => RawOpcode::ReopenIdx as u8,
            Insn::CursorHint { .. } => RawOpcode::CursorHint as u8,

            // Table locking
            Insn::TableLock { .. } => RawOpcode::TableLock as u8,

            // Integrity check

            // Triggers
            Insn::Raw { opcode, .. } => *opcode as u8,
        }
    }
    /// The registers (each with the length of the run it starts) and the
    /// cursors this instruction uses, for checking them against what the
    /// builder allocated. `Insn::Raw` reports none.
    pub(crate) fn handles(&self) -> (Vec<(Reg, i32)>, Vec<Cursor>) {
        let mut regs = Vec::new();
        let mut cursors = Vec::new();
        match self {
            Insn::Integer { dest, .. } => {
                regs.push((*dest, 1));
            }
            Insn::Int64 { dest, .. } => {
                regs.push((*dest, 1));
            }
            Insn::Real { dest, .. } => {
                regs.push((*dest, 1));
            }
            Insn::String8 { dest, .. } => {
                regs.push((*dest, 1));
            }
            Insn::Null { dest, count } => {
                regs.push((*dest, (*count).max(1)));
            }
            Insn::Add { lhs, rhs, dest } => {
                regs.push((*lhs, 1));
                regs.push((*rhs, 1));
                regs.push((*dest, 1));
            }
            Insn::Subtract { lhs, rhs, dest } => {
                regs.push((*lhs, 1));
                regs.push((*rhs, 1));
                regs.push((*dest, 1));
            }
            Insn::Multiply { lhs, rhs, dest } => {
                regs.push((*lhs, 1));
                regs.push((*rhs, 1));
                regs.push((*dest, 1));
            }
            Insn::Divide { lhs, rhs, dest } => {
                regs.push((*lhs, 1));
                regs.push((*rhs, 1));
                regs.push((*dest, 1));
            }
            Insn::Remainder { lhs, rhs, dest } => {
                regs.push((*lhs, 1));
                regs.push((*rhs, 1));
                regs.push((*dest, 1));
            }
            Insn::Concat { lhs, rhs, dest } => {
                regs.push((*lhs, 1));
                regs.push((*rhs, 1));
                regs.push((*dest, 1));
            }
            Insn::BitAnd { lhs, rhs, dest } => {
                regs.push((*lhs, 1));
                regs.push((*rhs, 1));
                regs.push((*dest, 1));
            }
            Insn::BitOr { lhs, rhs, dest } => {
                regs.push((*lhs, 1));
                regs.push((*rhs, 1));
                regs.push((*dest, 1));
            }
            Insn::ShiftLeft { lhs, rhs, dest } => {
                regs.push((*lhs, 1));
                regs.push((*rhs, 1));
                regs.push((*dest, 1));
            }
            Insn::ShiftRight { lhs, rhs, dest } => {
                regs.push((*lhs, 1));
                regs.push((*rhs, 1));
                regs.push((*dest, 1));
            }
            Insn::BitNot { src, dest } => {
                regs.push((*src, 1));
                regs.push((*dest, 1));
            }
            Insn::Not { src, dest } => {
                regs.push((*src, 1));
                regs.push((*dest, 1));
            }
            Insn::AddImm { dest, .. } => {
                regs.push((*dest, 1));
            }
            Insn::Copy { src, dest, count } => {
                regs.push((*src, *count));
                regs.push((*dest, *count));
            }
            Insn::SCopy { src, dest } => {
                regs.push((*src, 1));
                regs.push((*dest, 1));
            }
            Insn::Move { src, dest, count } => {
                regs.push((*src, *count));
                regs.push((*dest, *count));
            }
            Insn::IntCopy { src, dest } => {
                regs.push((*src, 1));
                regs.push((*dest, 1));
            }
            Insn::HaltIfNull { src, .. } => {
                regs.push((*src, 1));
            }
            Insn::Gosub { return_reg, .. } => {
                regs.push((*return_reg, 1));
            }
            Insn::Return { return_reg } => {
                regs.push((*return_reg, 1));
            }
            Insn::If { src, .. } => {
                regs.push((*src, 1));
            }
            Insn::IfNot { src, .. } => {
                regs.push((*src, 1));
            }
            Insn::IsNull { src, .. } => {
                regs.push((*src, 1));
            }
            Insn::NotNull { src, .. } => {
                regs.push((*src, 1));
            }
            Insn::Eq { lhs, rhs, .. } => {
                regs.push((*lhs, 1));
                regs.push((*rhs, 1));
            }
            Insn::Ne { lhs, rhs, .. } => {
                regs.push((*lhs, 1));
                regs.push((*rhs, 1));
            }
            Insn::Lt { lhs, rhs, .. } => {
                regs.push((*lhs, 1));
                regs.push((*rhs, 1));
            }
            Insn::Le { lhs, rhs, .. } => {
                regs.push((*lhs, 1));
                regs.push((*rhs, 1));
            }
            Insn::Gt { lhs, rhs, .. } => {
                regs.push((*lhs, 1));
                regs.push((*rhs, 1));
            }
            Insn::Ge { lhs, rhs, .. } => {
                regs.push((*lhs, 1));
                regs.push((*rhs, 1));
            }
            Insn::IfPos { src, .. } => {
                regs.push((*src, 1));
            }
            Insn::IfNotZero { src, .. } => {
                regs.push((*src, 1));
            }
            Insn::DecrJumpZero { src, .. } => {
                regs.push((*src, 1));
            }
            Insn::MustBeInt { src, .. } => {
                regs.push((*src, 1));
            }
            Insn::ResultRow { start, count } => {
                regs.push((*start, *count));
            }
            Insn::OpenRead { cursor, .. } => {
                cursors.push(*cursor);
            }
            Insn::OpenWrite { cursor, .. } => {
                cursors.push(*cursor);
            }
            Insn::OpenReadIndex { cursor, .. } => {
                cursors.push(*cursor);
            }
            Insn::OpenWriteIndex { cursor, .. } => {
                cursors.push(*cursor);
            }
            Insn::OpenEphemeral { cursor, .. } => {
                cursors.push(*cursor);
            }
            Insn::OpenEphemeralIndex { cursor, .. } => {
                cursors.push(*cursor);
            }
            Insn::Close { cursor } => {
                cursors.push(*cursor);
            }
            Insn::Rewind { cursor, .. } => {
                cursors.push(*cursor);
            }
            Insn::Next { cursor, .. } => {
                cursors.push(*cursor);
            }
            Insn::Prev { cursor, .. } => {
                cursors.push(*cursor);
            }
            Insn::Last { cursor, .. } => {
                cursors.push(*cursor);
            }
            Insn::SeekGE {
                cursor,
                key,
                num_fields,
                ..
            } => {
                cursors.push(*cursor);
                regs.push((*key, (*num_fields).max(1)));
            }
            Insn::SeekGT {
                cursor,
                key,
                num_fields,
                ..
            } => {
                cursors.push(*cursor);
                regs.push((*key, (*num_fields).max(1)));
            }
            Insn::SeekLE {
                cursor,
                key,
                num_fields,
                ..
            } => {
                cursors.push(*cursor);
                regs.push((*key, (*num_fields).max(1)));
            }
            Insn::SeekLT {
                cursor,
                key,
                num_fields,
                ..
            } => {
                cursors.push(*cursor);
                regs.push((*key, (*num_fields).max(1)));
            }
            Insn::SeekRowid { cursor, rowid, .. } => {
                cursors.push(*cursor);
                regs.push((*rowid, 1));
            }
            Insn::Column { cursor, dest, .. } => {
                cursors.push(*cursor);
                regs.push((*dest, 1));
            }
            Insn::Rowid { cursor, dest } => {
                cursors.push(*cursor);
                regs.push((*dest, 1));
            }
            Insn::NewRowid {
                cursor,
                dest,
                prev_rowid,
            } => {
                cursors.push(*cursor);
                regs.push((*dest, 1));
                regs.extend(prev_rowid.map(|r| (r, 1)));
            }
            Insn::Insert {
                cursor,
                data,
                rowid,
            } => {
                cursors.push(*cursor);
                regs.push((*data, 1));
                regs.push((*rowid, 1));
            }
            Insn::Delete { cursor } => {
                cursors.push(*cursor);
            }
            Insn::MakeRecord {
                start, count, dest, ..
            } => {
                regs.push((*start, *count));
                regs.push((*dest, 1));
            }
            Insn::IdxInsert { cursor, key } => {
                cursors.push(*cursor);
                regs.push((*key, 1));
            }
            Insn::IdxDelete {
                cursor,
                key,
                num_fields,
            } => {
                cursors.push(*cursor);
                regs.push((*key, (*num_fields).max(1)));
            }
            Insn::IdxRowid { cursor, dest } => {
                cursors.push(*cursor);
                regs.push((*dest, 1));
            }
            Insn::InitCoroutine { coroutine, .. } => {
                regs.push((*coroutine, 1));
            }
            Insn::Yield { coroutine } => {
                regs.push((*coroutine, 1));
            }
            Insn::EndCoroutine { coroutine } => {
                regs.push((*coroutine, 1));
            }
            Insn::AggStep {
                args,
                num_args,
                accum,
                ..
            } => {
                regs.push((*args, *num_args));
                regs.push((*accum, 1));
            }
            Insn::AggInverse {
                args,
                num_args,
                accum,
                ..
            } => {
                regs.push((*args, *num_args));
                regs.push((*accum, 1));
            }
            Insn::AggFinal { accum, .. } => {
                regs.push((*accum, 1));
            }
            Insn::AggValue { accum, dest, .. } => {
                regs.push((*accum, 1));
                regs.push((*dest, 1));
            }
            Insn::Function {
                args,
                num_args,
                dest,
                ..
            } => {
                regs.push((*args, *num_args));
                regs.push((*dest, 1));
            }
            Insn::PureFunc {
                args,
                num_args,
                dest,
                ..
            } => {
                regs.push((*args, *num_args));
                regs.push((*dest, 1));
            }
            Insn::And { lhs, rhs, dest } => {
                regs.push((*lhs, 1));
                regs.push((*rhs, 1));
                regs.push((*dest, 1));
            }
            Insn::Or { lhs, rhs, dest } => {
                regs.push((*lhs, 1));
                regs.push((*rhs, 1));
                regs.push((*dest, 1));
            }
            Insn::Cast { src, .. } => {
                regs.push((*src, 1));
            }
            Insn::Affinity { start, affinities } => {
                regs.push((*start, affinities.len() as i32));
            }
            Insn::RealAffinity { src } => {
                regs.push((*src, 1));
            }
            Insn::IsType { cursor, .. } => {
                cursors.push(*cursor);
            }
            Insn::IsTypeReg { src, .. } => {
                regs.push((*src, 1));
            }
            Insn::IsTrue { src, dest, .. } => {
                regs.push((*src, 1));
                regs.push((*dest, 1));
            }
            Insn::Blob { dest, .. } => {
                regs.push((*dest, 1));
            }
            Insn::String { dest, .. } => {
                regs.push((*dest, 1));
            }
            Insn::Variable { dest, .. } => {
                regs.push((*dest, 1));
            }
            Insn::SoftNull { dest } => {
                regs.push((*dest, 1));
            }
            Insn::ZeroOrNull {
                src,
                dest,
                null_check,
            } => {
                regs.push((*src, 1));
                regs.push((*dest, 1));
                regs.push((*null_check, 1));
            }
            Insn::NullRow { cursor } => {
                cursors.push(*cursor);
            }
            Insn::BeginSubrtn { return_reg } => {
                regs.push((*return_reg, 1));
            }
            Insn::Found {
                cursor,
                key,
                num_fields,
                ..
            } => {
                cursors.push(*cursor);
                regs.push((*key, (*num_fields).max(1)));
            }
            Insn::NotFound {
                cursor,
                key,
                num_fields,
                ..
            } => {
                cursors.push(*cursor);
                regs.push((*key, (*num_fields).max(1)));
            }
            Insn::NotExists { cursor, rowid, .. } => {
                cursors.push(*cursor);
                regs.push((*rowid, 1));
            }
            Insn::NoConflict {
                cursor,
                key,
                num_fields,
                ..
            } => {
                cursors.push(*cursor);
                regs.push((*key, (*num_fields).max(1)));
            }
            Insn::IfNoHope {
                cursor,
                key,
                num_fields,
                ..
            } => {
                cursors.push(*cursor);
                regs.push((*key, (*num_fields).max(1)));
            }
            Insn::IfNullRow { cursor, dest, .. } => {
                cursors.push(*cursor);
                regs.push((*dest, 1));
            }
            Insn::IdxGE {
                cursor,
                key,
                num_fields,
                ..
            } => {
                cursors.push(*cursor);
                regs.push((*key, (*num_fields).max(1)));
            }
            Insn::IdxGT {
                cursor,
                key,
                num_fields,
                ..
            } => {
                cursors.push(*cursor);
                regs.push((*key, (*num_fields).max(1)));
            }
            Insn::IdxLE {
                cursor,
                key,
                num_fields,
                ..
            } => {
                cursors.push(*cursor);
                regs.push((*key, (*num_fields).max(1)));
            }
            Insn::IdxLT {
                cursor,
                key,
                num_fields,
                ..
            } => {
                cursors.push(*cursor);
                regs.push((*key, (*num_fields).max(1)));
            }
            Insn::Sequence { cursor, dest } => {
                cursors.push(*cursor);
                regs.push((*dest, 1));
            }
            Insn::SequenceTest { cursor, .. } => {
                cursors.push(*cursor);
            }
            Insn::RowData { cursor, dest } => {
                cursors.push(*cursor);
                regs.push((*dest, 1));
            }
            Insn::DeferredSeek {
                cursor,
                table_cursor,
            } => {
                cursors.push(*cursor);
                cursors.push(*table_cursor);
            }
            Insn::FinishSeek { cursor } => {
                cursors.push(*cursor);
            }
            Insn::SeekEnd { cursor } => {
                cursors.push(*cursor);
            }
            Insn::SeekHit { cursor, .. } => {
                cursors.push(*cursor);
            }
            Insn::ColumnsUsed { cursor } => {
                cursors.push(*cursor);
            }
            Insn::OpenDup {
                cursor,
                orig_cursor,
            } => {
                cursors.push(*cursor);
                cursors.push(*orig_cursor);
            }
            Insn::OpenAutoindex { cursor, .. } => {
                cursors.push(*cursor);
            }
            Insn::OpenPseudo {
                cursor, content, ..
            } => {
                cursors.push(*cursor);
                regs.push((*content, 1));
            }
            Insn::RowCell { cursor, dest } => {
                cursors.push(*cursor);
                regs.push((*dest, 1));
            }
            Insn::SorterOpen { cursor, .. } => {
                cursors.push(*cursor);
            }
            Insn::SorterSort { cursor, .. } => {
                cursors.push(*cursor);
            }
            Insn::Sort { cursor, .. } => {
                cursors.push(*cursor);
            }
            Insn::SorterNext { cursor, .. } => {
                cursors.push(*cursor);
            }
            Insn::SorterData {
                cursor,
                dest,
                pseudo_cursor,
            } => {
                cursors.push(*cursor);
                regs.push((*dest, 1));
                cursors.extend(*pseudo_cursor);
            }
            Insn::SorterInsert { cursor, key } => {
                cursors.push(*cursor);
                regs.push((*key, 1));
            }
            Insn::SorterCompare {
                cursor,
                key,
                num_fields,
                ..
            } => {
                cursors.push(*cursor);
                regs.push((*key, (*num_fields).max(1)));
            }
            Insn::ResetSorter { cursor } => {
                cursors.push(*cursor);
            }
            Insn::JournalMode { dest, .. } => {
                regs.push((*dest, 1));
            }
            Insn::CreateBtree { dest, .. } => {
                regs.push((*dest, 1));
            }
            Insn::ReadCookie { dest, .. } => {
                regs.push((*dest, 1));
            }
            Insn::Count { cursor, dest } => {
                cursors.push(*cursor);
                regs.push((*dest, 1));
            }
            Insn::MaxPgcnt { dest, .. } => {
                regs.push((*dest, 1));
            }
            Insn::Pagecount { dest, .. } => {
                regs.push((*dest, 1));
            }
            Insn::ClrSubtype { src } => {
                regs.push((*src, 1));
            }
            Insn::GetSubtype { src, dest } => {
                regs.push((*src, 1));
                regs.push((*dest, 1));
            }
            Insn::SetSubtype { src, dest } => {
                regs.push((*src, 1));
                regs.push((*dest, 1));
            }
            Insn::CursorLock { cursor } => {
                cursors.push(*cursor);
            }
            Insn::CursorUnlock { cursor } => {
                cursors.push(*cursor);
            }
            Insn::IfSizeBetween { cursor, .. } => {
                cursors.push(*cursor);
            }
            Insn::IfEmpty { cursor, .. } => {
                cursors.push(*cursor);
            }
            Insn::MemMax { accum, value } => {
                regs.push((*accum, 1));
                regs.push((*value, 1));
            }
            Insn::OffsetLimit {
                limit,
                dest,
                offset,
            } => {
                regs.push((*limit, 1));
                regs.push((*dest, 1));
                regs.push((*offset, 1));
            }
            Insn::ReleaseReg { start, count, .. } => {
                regs.push((*start, *count));
            }
            Insn::RowSetAdd { rowset, value } => {
                regs.push((*rowset, 1));
                regs.push((*value, 1));
            }
            Insn::RowSetRead { rowset, dest, .. } => {
                regs.push((*rowset, 1));
                regs.push((*dest, 1));
            }
            Insn::RowSetTest { rowset, value, .. } => {
                regs.push((*rowset, 1));
                regs.push((*value, 1));
            }
            Insn::FilterAdd {
                filter,
                key_start,
                key_count,
            } => {
                regs.push((*filter, 1));
                regs.push((*key_start, *key_count));
            }
            Insn::Filter {
                filter,
                key_start,
                key_count,
                ..
            } => {
                regs.push((*filter, 1));
                regs.push((*key_start, *key_count));
            }
            Insn::Compare { lhs, rhs, key_info } => {
                regs.push((*lhs, key_info.fields.len() as i32));
                regs.push((*rhs, key_info.fields.len() as i32));
            }
            Insn::CollSeq { dest, .. } => {
                regs.extend(dest.map(|r| (r, 1)));
            }
            Insn::ReopenIdx { cursor, .. } => {
                cursors.push(*cursor);
            }
            Insn::CursorHint { cursor } => {
                cursors.push(*cursor);
            }
            _ => {}
        }
        (regs, cursors)
    }

    /// Extract the operands (P1, P2, P3, P5) for this instruction
    ///
    /// Returns (p1, p2, p3, p5). P4 is handled separately.
    pub(crate) fn operands(&self) -> (i32, i32, i32, u16) {
        match self {
            // Constants
            Insn::Integer { value, dest } => (*value, dest.0, 0, 0),
            Insn::Int64 { value, dest } => {
                let (lo, hi) = split64(*value as u64);
                (lo, dest.0, hi, 0)
            }
            Insn::Real { value, dest } => {
                let (lo, hi) = split64(value.to_bits());
                (lo, dest.0, hi, 0)
            }
            Insn::String8 { dest, .. } => (0, dest.0, 0, 0),
            Insn::Null { dest, count } => (0, dest.0, dest.0 + count - 1, 0),

            // Arithmetic - Note: SQLite's Subtract/Divide compute P2 op P1, not P1 op P2
            Insn::Add { lhs, rhs, dest } => (lhs.0, rhs.0, dest.0, 0),
            Insn::Subtract { lhs, rhs, dest } => (rhs.0, lhs.0, dest.0, 0), // Swap for P2-P1
            Insn::Multiply { lhs, rhs, dest } => (lhs.0, rhs.0, dest.0, 0),
            Insn::Divide { lhs, rhs, dest } => (rhs.0, lhs.0, dest.0, 0), // Swap for P2/P1
            Insn::Remainder { lhs, rhs, dest } => (rhs.0, lhs.0, dest.0, 0), // Swap for P2%P1
            Insn::Concat { lhs, rhs, dest } => (rhs.0, lhs.0, dest.0, 0), // P2||P1, so swap

            // Bitwise - Note: SQLite computes P2 op P1
            Insn::BitAnd { lhs, rhs, dest } => (lhs.0, rhs.0, dest.0, 0),
            Insn::BitOr { lhs, rhs, dest } => (lhs.0, rhs.0, dest.0, 0),
            Insn::ShiftLeft { lhs, rhs, dest } => (rhs.0, lhs.0, dest.0, 0), // P2 << P1
            Insn::ShiftRight { lhs, rhs, dest } => (rhs.0, lhs.0, dest.0, 0), // P2 >> P1
            Insn::BitNot { src, dest } => (src.0, dest.0, 0, 0),

            // Logical
            Insn::Not { src, dest } => (src.0, dest.0, 0, 0),
            Insn::AddImm { dest, value } => (dest.0, *value, 0, 0),

            // Register operations
            Insn::Copy { src, dest, count } => (src.0, dest.0, *count - 1, 0),
            Insn::SCopy { src, dest } => (src.0, dest.0, 0, 0),
            Insn::Move { src, dest, count } => (src.0, dest.0, *count, 0),
            Insn::IntCopy { src, dest } => (src.0, dest.0, 0, 0),

            // Control flow
            Insn::Halt => (0, 0, 0, 0),
            Insn::HaltWithError {
                error_code,
                on_error,
            } => (*error_code, *on_error, 0, 0),
            Insn::HaltWithMessage {
                error_code,
                on_error,
                ..
            } => (*error_code, *on_error, 0, 0),
            Insn::HaltIfNull {
                src,
                error_code,
                on_error,
                ..
            } => (*error_code, *on_error, src.0, 0),
            Insn::Goto { target } => (0, target.0, 0, 0),
            Insn::Gosub { return_reg, target } => (return_reg.0, target.0, 0, 0),
            // P3 = 1: a register without an address falls through (BeginSubrtn).
            Insn::Return { return_reg } => (return_reg.0, 0, 1, 0),
            Insn::If {
                src,
                target,
                jump_if_null,
            } => (src.0, target.0, if *jump_if_null { 1 } else { 0 }, 0),
            Insn::IfNot {
                src,
                target,
                jump_if_null,
            } => (src.0, target.0, if *jump_if_null { 1 } else { 0 }, 0),
            Insn::IsNull { src, target } => (src.0, target.0, 0, 0),
            Insn::NotNull { src, target } => (src.0, target.0, 0, 0),
            Insn::Once { target } => (0, target.0, 0, 0),
            Insn::Jump { neg, zero, pos } => (neg.0, zero.0, pos.0, 0),

            // Comparisons - Jump to P2 if P3 op P1
            // For lhs op rhs: P1=rhs, P3=lhs, P2=target
            Insn::Eq {
                lhs,
                rhs,
                target,
                flags,
            } => (rhs.0, target.0, lhs.0, flags.p5()),
            Insn::Ne {
                lhs,
                rhs,
                target,
                flags,
            } => (rhs.0, target.0, lhs.0, flags.p5()),
            Insn::Lt {
                lhs,
                rhs,
                target,
                flags,
            } => (rhs.0, target.0, lhs.0, flags.p5()),
            Insn::Le {
                lhs,
                rhs,
                target,
                flags,
            } => (rhs.0, target.0, lhs.0, flags.p5()),
            Insn::Gt {
                lhs,
                rhs,
                target,
                flags,
            } => (rhs.0, target.0, lhs.0, flags.p5()),
            Insn::Ge {
                lhs,
                rhs,
                target,
                flags,
            } => (rhs.0, target.0, lhs.0, flags.p5()),

            // Register tests
            Insn::IfPos {
                src,
                target,
                decrement,
            } => (src.0, target.0, *decrement, 0),
            Insn::IfNotZero { src, target } => (src.0, target.0, 0, 0),
            Insn::DecrJumpZero { src, target } => (src.0, target.0, 0, 0),
            Insn::MustBeInt { src, target } => (src.0, target.0, 0, 0),

            // Results
            Insn::ResultRow { start, count } => (start.0, *count, 0, 0),

            // Cursor operations
            Insn::OpenRead {
                cursor,
                root_page,
                db_num,
                ..
            } => (cursor.0, *root_page, *db_num, 0),
            Insn::OpenWrite {
                cursor,
                root_page,
                db_num,
                ..
            } => (cursor.0, *root_page, *db_num, 0),
            Insn::OpenReadIndex {
                cursor,
                root_page,
                db_num,
                ..
            }
            | Insn::OpenWriteIndex {
                cursor,
                root_page,
                db_num,
                ..
            } => (cursor.0, *root_page, *db_num, 0),
            Insn::OpenEphemeral {
                cursor,
                num_columns,
            } => (cursor.0, *num_columns, 0, 0),
            Insn::OpenEphemeralIndex { cursor, key_info } => {
                (cursor.0, key_info.num_columns(), 0, 0)
            }
            Insn::Close { cursor } => (cursor.0, 0, 0, 0),
            Insn::Rewind { cursor, target } => (cursor.0, target.0, 0, 0),
            Insn::Next { cursor, target } => (cursor.0, target.0, 0, 0),
            Insn::Prev { cursor, target } => (cursor.0, target.0, 0, 0),
            Insn::Last { cursor, target } => (cursor.0, target.0, 0, 0),
            Insn::SeekGE {
                cursor,
                target,
                key,
                ..
            } => (cursor.0, target.0, key.0, 0),
            Insn::SeekGT {
                cursor,
                target,
                key,
                ..
            } => (cursor.0, target.0, key.0, 0),
            Insn::SeekLE {
                cursor,
                target,
                key,
                ..
            } => (cursor.0, target.0, key.0, 0),
            Insn::SeekLT {
                cursor,
                target,
                key,
                ..
            } => (cursor.0, target.0, key.0, 0),
            Insn::SeekRowid {
                cursor,
                target,
                rowid,
            } => (cursor.0, target.0, rowid.0, 0),
            Insn::Column {
                cursor,
                column,
                dest,
            } => (cursor.0, *column, dest.0, 0),
            Insn::Rowid { cursor, dest } => (cursor.0, dest.0, 0, 0),
            Insn::NewRowid {
                cursor,
                dest,
                prev_rowid,
            } => (cursor.0, dest.0, prev_rowid.map_or(0, |r| r.0), 0),
            Insn::Insert {
                cursor,
                data,
                rowid,
            } => (cursor.0, data.0, rowid.0, 0),
            Insn::Delete { cursor } => (cursor.0, 0, 0, 0),
            Insn::MakeRecord {
                start, count, dest, ..
            } => (start.0, *count, dest.0, 0),

            // Index operations
            Insn::IdxInsert { cursor, key } => (cursor.0, key.0, 0, 0),
            Insn::IdxDelete {
                cursor,
                key,
                num_fields,
            } => (cursor.0, key.0, 0, *num_fields as u16),
            Insn::IdxRowid { cursor, dest } => (cursor.0, dest.0, 0, 0),

            // Init
            Insn::Init { target } => (0, target.0, 0, 0),

            // Coroutines
            Insn::InitCoroutine {
                coroutine,
                target,
                end,
            } => (coroutine.0, target.0, end.0, 0),
            Insn::Yield { coroutine } => (coroutine.0, 0, 0, 0),
            Insn::EndCoroutine { coroutine } => (coroutine.0, 0, 0, 0),

            // Aggregation/Functions
            Insn::AggStep { args, accum, .. } | Insn::AggInverse { args, accum, .. } => {
                (0, args.0, accum.0, 0)
            }
            Insn::AggValue { accum, dest, .. } => (accum.0, 0, dest.0, 0),
            Insn::Function { args, dest, .. } | Insn::PureFunc { args, dest, .. } => {
                (0, args.0, dest.0, 0)
            }
            Insn::AggFinal { accum, .. } => (accum.0, 0, 0, 0),

            // Logical
            Insn::And { lhs, rhs, dest } => (lhs.0, rhs.0, dest.0, 0),
            Insn::Or { lhs, rhs, dest } => (lhs.0, rhs.0, dest.0, 0),

            // Type operations
            Insn::Cast { src, affinity } => (src.0, affinity.code() as i32, 0, 0),
            Insn::Affinity { start, affinities } => (start.0, affinities.len() as i32, 0, 0),
            Insn::RealAffinity { src } => (src.0, 0, 0, 0),
            Insn::IsType {
                cursor,
                target,
                column,
                type_mask,
            } => (cursor.0, target.0, *column, *type_mask),
            Insn::IsTypeReg {
                src,
                target,
                type_mask,
            } => (-1, target.0, src.0, *type_mask),
            Insn::IsTrue {
                src,
                dest,
                null_value,
            } => (src.0, dest.0, *null_value, 0),

            // Blob/String
            Insn::Blob { value, dest } => (value.len() as i32, dest.0, 0, 0),
            Insn::String { value, dest } => (value.len() as i32, dest.0, 0, 0),
            Insn::Variable { param, dest } => (*param, dest.0, 0, 0),

            // Null operations
            Insn::SoftNull { dest } => (dest.0, 0, 0, 0),
            Insn::ZeroOrNull {
                src,
                dest,
                null_check,
            } => (src.0, dest.0, null_check.0, 0),
            Insn::NullRow { cursor } => (cursor.0, 0, 0, 0),

            // Subroutines
            Insn::BeginSubrtn { return_reg } => (0, return_reg.0, 0, 0),

            // Seek/Search
            Insn::Found {
                cursor,
                target,
                key,
                ..
            } => (cursor.0, target.0, key.0, 0),
            Insn::NotFound {
                cursor,
                target,
                key,
                ..
            } => (cursor.0, target.0, key.0, 0),
            Insn::NotExists {
                cursor,
                target,
                rowid,
            } => (cursor.0, target.0, rowid.0, 0),
            Insn::NoConflict {
                cursor,
                target,
                key,
                ..
            } => (cursor.0, target.0, key.0, 0),
            Insn::IfNoHope {
                cursor,
                target,
                key,
                ..
            } => (cursor.0, target.0, key.0, 0),
            Insn::IfNullRow {
                cursor,
                target,
                dest,
            } => (cursor.0, target.0, dest.0, 0),

            // Index comparisons
            Insn::IdxGE {
                cursor,
                target,
                key,
                ..
            } => (cursor.0, target.0, key.0, 0),
            Insn::IdxGT {
                cursor,
                target,
                key,
                ..
            } => (cursor.0, target.0, key.0, 0),
            Insn::IdxLE {
                cursor,
                target,
                key,
                ..
            } => (cursor.0, target.0, key.0, 0),
            Insn::IdxLT {
                cursor,
                target,
                key,
                ..
            } => (cursor.0, target.0, key.0, 0),

            // Advanced cursor
            Insn::Sequence { cursor, dest } => (cursor.0, dest.0, 0, 0),
            Insn::SequenceTest { cursor, target } => (cursor.0, target.0, 0, 0),
            Insn::RowData { cursor, dest } => (cursor.0, dest.0, 0, 0),
            Insn::DeferredSeek {
                cursor,
                table_cursor,
            } => (cursor.0, 0, table_cursor.0, 0),
            Insn::FinishSeek { cursor } => (cursor.0, 0, 0, 0),
            Insn::SeekEnd { cursor } => (cursor.0, 0, 0, 0),
            Insn::SeekHit {
                cursor,
                adjustment,
                low,
            } => (cursor.0, *adjustment, *low, 0),
            Insn::SeekScan { steps, target } => ((*steps).max(0), target.0, 0, 0),
            Insn::ColumnsUsed { cursor } => (cursor.0, 0, 0, 0),
            Insn::OpenDup {
                cursor,
                orig_cursor,
            } => (cursor.0, orig_cursor.0, 0, 0),
            Insn::OpenAutoindex { cursor, key_info } => (cursor.0, key_info.num_columns(), 0, 0),
            Insn::OpenPseudo {
                cursor,
                content,
                num_columns,
            } => (cursor.0, content.0, *num_columns, 0),
            Insn::RowCell { cursor, dest } => (cursor.0, dest.0, 0, 0),

            // Sorter
            Insn::SorterOpen { cursor, key_info } => (cursor.0, key_info.num_columns(), 0, 0),
            Insn::SorterSort { cursor, target } => (cursor.0, target.0, 0, 0),
            Insn::Sort { cursor, target } => (cursor.0, target.0, 0, 0),
            Insn::SorterNext { cursor, target } => (cursor.0, target.0, 0, 0),
            Insn::SorterData {
                cursor,
                dest,
                pseudo_cursor,
            } => (cursor.0, dest.0, pseudo_cursor.unwrap_or(*cursor).0, 0),
            Insn::SorterInsert { cursor, key } => (cursor.0, key.0, 0, 0),
            Insn::SorterCompare {
                cursor,
                target,
                key,
                ..
            } => (cursor.0, target.0, key.0, 0),
            Insn::ResetSorter { cursor } => (cursor.0, 0, 0, 0),

            // Foreign keys
            Insn::FkCheck => (0, 0, 0, 0),
            Insn::FkCounter {
                counter_type,
                amount,
            } => (*counter_type, *amount, 0, 0),
            Insn::FkIfZero {
                counter_type,
                target,
            } => (*counter_type, target.0, 0, 0),

            // Transactions
            Insn::Transaction { db_num, write } => (*db_num, *write, 0, 0),
            Insn::AutoCommit {
                auto_commit,
                rollback,
            } => (*auto_commit, *rollback, 0, 0),
            Insn::Checkpoint { db_num, mode } => (*db_num, *mode, 0, 0),
            Insn::JournalMode { db_num, dest, mode } => (*db_num, dest.0, *mode, 0),
            Insn::Vacuum { db_num } => (*db_num, 0, 0, 0),

            // Schema
            Insn::CreateBtree {
                db_num,
                dest,
                flags,
            } => (*db_num, dest.0, *flags, 0),
            Insn::LoadAnalysis { db_num } => (*db_num, 0, 0, 0),
            Insn::Destroy { root_page, db_num } => (*root_page, *db_num, 0, 0),
            Insn::Clear {
                root_page,
                db_num,
                reset_rowid,
            } => (*root_page, *db_num, *reset_rowid, 0),

            // Cookies
            Insn::ReadCookie {
                db_num,
                dest,
                cookie,
            } => (*db_num, dest.0, *cookie, 0),
            Insn::SetCookie {
                db_num,
                cookie,
                value,
            } => (*db_num, *cookie, *value, 0),

            // Statistics
            Insn::Count { cursor, dest } => (cursor.0, dest.0, 0, 0),
            Insn::MaxPgcnt {
                db_num,
                dest,
                new_max,
            } => (*db_num, dest.0, *new_max, 0),
            Insn::Pagecount { db_num, dest } => (*db_num, dest.0, 0, 0),

            // Virtual tables
            Insn::VBegin => (0, 0, 0, 0),

            // Misc
            Insn::Noop => (0, 0, 0, 0),
            Insn::Explain => (0, 0, 0, 0),

            // Subtype operations
            Insn::ClrSubtype { src } => (src.0, 0, 0, 0),
            Insn::GetSubtype { src, dest } => (src.0, dest.0, 0, 0),
            Insn::SetSubtype { src, dest } => (src.0, dest.0, 0, 0),

            // Cursor locking
            Insn::CursorLock { cursor } => (cursor.0, 0, 0, 0),
            Insn::CursorUnlock { cursor } => (cursor.0, 0, 0, 0),

            // Statement control
            Insn::Expire {
                current_only,
                deferred,
            } => (*current_only, *deferred, 0, 0),
            Insn::ResetCount => (0, 0, 0, 0),

            // Vacuum
            Insn::IncrVacuum { db_num, target } => (*db_num, target.0, 0, 0),

            // Size estimation
            Insn::IfSizeBetween {
                cursor,
                target,
                lower,
                ..
            } => (cursor.0, target.0, *lower, 0),
            Insn::IfEmpty { cursor, target } => (cursor.0, target.0, 0, 0),

            // Debug/tracing
            Insn::Abortable => (0, 0, 0, 0),
            Insn::Trace => (0, 0, 0, 0),

            // Memory operations
            Insn::MemMax { accum, value } => (accum.0, value.0, 0, 0),
            Insn::OffsetLimit {
                limit,
                dest,
                offset,
            } => (limit.0, dest.0, offset.0, 0),
            Insn::ReleaseReg {
                start,
                count,
                mask,
                flags,
            } => (start.0, *count, *mask, *flags),

            // RowSet operations
            Insn::RowSetAdd { rowset, value } => (rowset.0, value.0, 0, 0),
            Insn::RowSetRead {
                rowset,
                target,
                dest,
            } => (rowset.0, target.0, dest.0, 0),
            Insn::RowSetTest {
                rowset,
                target,
                value,
                ..
            } => (rowset.0, target.0, value.0, 0),

            // Bloom filter operations
            Insn::FilterAdd {
                filter, key_start, ..
            } => (filter.0, 0, key_start.0, 0),
            Insn::Filter {
                filter,
                target,
                key_start,
                ..
            } => (filter.0, target.0, key_start.0, 0),

            // Comparison
            Insn::ElseEq { target } => (0, target.0, 0, 0),

            // Advanced comparison
            Insn::Permutation => (0, 0, 0, 0),
            Insn::Compare { lhs, rhs, key_info } => (lhs.0, rhs.0, key_info.fields.len() as i32, 0),

            // Collation
            Insn::CollSeq { dest, .. } => (dest.map_or(0, |r| r.0), 0, 0, 0),

            // Advanced cursor
            Insn::ReopenIdx {
                cursor,
                root_page,
                db_num,
                ..
            } => (cursor.0, *root_page, *db_num, 0),
            Insn::CursorHint { cursor } => (cursor.0, 0, 0, 0),

            // Table locking
            Insn::TableLock {
                db_num,
                root,
                write,
            } => (*db_num, *root, *write, 0),

            // Integrity check

            // Triggers

            // Raw
            Insn::Raw { p1, p2, p3, p5, .. } => (*p1, *p2, *p3, *p5),
        }
    }

    /// Get the P4 value if this instruction has one
    pub(crate) fn p4(&self) -> Option<InsnP4> {
        match self {
            Insn::String8 { value, .. } => Some(InsnP4::String(value.clone())),
            Insn::Blob { value, .. } => Some(InsnP4::Bytes(value.clone())),
            // The type of a column past the end of the row: NULL (SQLITE_NULL
            // is 5; SQLite uses 1 << (P4 - 1)).
            Insn::IsType { .. } => Some(InsnP4::Int(5)),
            Insn::SeekGE { num_fields, .. }
            | Insn::SeekGT { num_fields, .. }
            | Insn::SeekLE { num_fields, .. }
            | Insn::SeekLT { num_fields, .. }
            | Insn::Found { num_fields, .. }
            | Insn::NotFound { num_fields, .. }
            | Insn::NoConflict { num_fields, .. }
            | Insn::IfNoHope { num_fields, .. }
            | Insn::IdxGE { num_fields, .. }
            | Insn::IdxGT { num_fields, .. }
            | Insn::IdxLE { num_fields, .. }
            | Insn::IdxLT { num_fields, .. }
            | Insn::SorterCompare { num_fields, .. } => Some(InsnP4::Int(*num_fields)),
            Insn::OpenEphemeralIndex { key_info, .. }
            | Insn::OpenAutoindex { key_info, .. }
            | Insn::SorterOpen { key_info, .. }
            | Insn::Compare { key_info, .. }
            | Insn::OpenReadIndex { key_info, .. }
            | Insn::OpenWriteIndex { key_info, .. }
            | Insn::ReopenIdx { key_info, .. } => Some(InsnP4::KeyInfo(key_info.clone())),
            Insn::IdxDelete { .. } => Some(InsnP4::EmptyIndex),
            Insn::IfSizeBetween { upper, .. } => Some(InsnP4::Int(*upper)),
            Insn::OpenRead { num_columns, .. } | Insn::OpenWrite { num_columns, .. } => {
                Some(InsnP4::Int((*num_columns).max(0)))
            }
            Insn::Filter { key_count, .. } | Insn::FilterAdd { key_count, .. } => {
                Some(InsnP4::Int(*key_count))
            }
            Insn::RowSetTest { set_num, .. } => Some(InsnP4::Int(*set_num)),
            Insn::Affinity { affinities, .. } => Some(InsnP4::String(affinity_string(affinities))),
            Insn::MakeRecord { affinities, .. } if !affinities.is_empty() => {
                Some(InsnP4::String(affinity_string(affinities)))
            }
            Insn::String { value, .. } => Some(InsnP4::String(value.clone())),
            Insn::HaltWithMessage { message, .. } | Insn::HaltIfNull { message, .. } => {
                Some(InsnP4::String(message.clone()))
            }
            Insn::Raw { p4: P4::Int(i), .. } => Some(InsnP4::Int(*i)),
            Insn::Raw {
                p4: P4::String(s), ..
            } => Some(InsnP4::String(s.clone())),
            _ => None,
        }
    }

    /// Get a human-readable name for this instruction
    pub fn name(&self) -> &'static str {
        match self {
            Insn::Integer { .. } => "Integer",
            Insn::Int64 { .. } => "Int64",
            Insn::Real { .. } => "Real",
            Insn::String8 { .. } => "String8",
            Insn::Null { .. } => "Null",
            Insn::Add { .. } => "Add",
            Insn::Subtract { .. } => "Subtract",
            Insn::Multiply { .. } => "Multiply",
            Insn::Divide { .. } => "Divide",
            Insn::Remainder { .. } => "Remainder",
            Insn::Concat { .. } => "Concat",
            Insn::BitAnd { .. } => "BitAnd",
            Insn::BitOr { .. } => "BitOr",
            Insn::ShiftLeft { .. } => "ShiftLeft",
            Insn::ShiftRight { .. } => "ShiftRight",
            Insn::BitNot { .. } => "BitNot",
            Insn::Not { .. } => "Not",
            Insn::AddImm { .. } => "AddImm",
            Insn::Copy { .. } => "Copy",
            Insn::SCopy { .. } => "SCopy",
            Insn::Move { .. } => "Move",
            Insn::IntCopy { .. } => "IntCopy",
            Insn::Halt => "Halt",
            Insn::HaltWithError { .. } => "Halt",
            Insn::HaltWithMessage { .. } => "Halt",
            Insn::HaltIfNull { .. } => "HaltIfNull",
            Insn::Goto { .. } => "Goto",
            Insn::Gosub { .. } => "Gosub",
            Insn::Return { .. } => "Return",
            Insn::If { .. } => "If",
            Insn::IfNot { .. } => "IfNot",
            Insn::IsNull { .. } => "IsNull",
            Insn::NotNull { .. } => "NotNull",
            Insn::Once { .. } => "Once",
            Insn::Jump { .. } => "Jump",
            Insn::Eq { .. } => "Eq",
            Insn::Ne { .. } => "Ne",
            Insn::Lt { .. } => "Lt",
            Insn::Le { .. } => "Le",
            Insn::Gt { .. } => "Gt",
            Insn::Ge { .. } => "Ge",
            Insn::IfPos { .. } => "IfPos",
            Insn::IfNotZero { .. } => "IfNotZero",
            Insn::DecrJumpZero { .. } => "DecrJumpZero",
            Insn::MustBeInt { .. } => "MustBeInt",
            Insn::ResultRow { .. } => "ResultRow",
            Insn::OpenRead { .. } => "OpenRead",
            Insn::OpenWrite { .. } => "OpenWrite",
            Insn::OpenReadIndex { .. } => "OpenRead",
            Insn::OpenWriteIndex { .. } => "OpenWrite",
            Insn::OpenEphemeral { .. } => "OpenEphemeral",
            Insn::OpenEphemeralIndex { .. } => "OpenEphemeral",
            Insn::Close { .. } => "Close",
            Insn::Rewind { .. } => "Rewind",
            Insn::Next { .. } => "Next",
            Insn::Prev { .. } => "Prev",
            Insn::Last { .. } => "Last",
            Insn::SeekGE { .. } => "SeekGE",
            Insn::SeekGT { .. } => "SeekGT",
            Insn::SeekLE { .. } => "SeekLE",
            Insn::SeekLT { .. } => "SeekLT",
            Insn::SeekRowid { .. } => "SeekRowid",
            Insn::Column { .. } => "Column",
            Insn::Rowid { .. } => "Rowid",
            Insn::NewRowid { .. } => "NewRowid",
            Insn::Insert { .. } => "Insert",
            Insn::Delete { .. } => "Delete",
            Insn::MakeRecord { .. } => "MakeRecord",
            Insn::IdxInsert { .. } => "IdxInsert",
            Insn::IdxDelete { .. } => "IdxDelete",
            Insn::IdxRowid { .. } => "IdxRowid",
            Insn::Init { .. } => "Init",
            Insn::InitCoroutine { .. } => "InitCoroutine",
            Insn::Yield { .. } => "Yield",
            Insn::EndCoroutine { .. } => "EndCoroutine",
            Insn::AggStep { .. } => "AggStep",
            Insn::AggFinal { .. } => "AggFinal",
            Insn::AggValue { .. } => "AggValue",
            Insn::AggInverse { .. } => "AggInverse",
            Insn::Function { .. } => "Function",
            Insn::PureFunc { .. } => "PureFunc",

            // Logical
            Insn::And { .. } => "And",
            Insn::Or { .. } => "Or",

            // Type operations
            Insn::Cast { .. } => "Cast",
            Insn::Affinity { .. } => "Affinity",
            Insn::RealAffinity { .. } => "RealAffinity",
            Insn::IsType { .. } | Insn::IsTypeReg { .. } => "IsType",
            Insn::IsTrue { .. } => "IsTrue",

            // Blob/String
            Insn::Blob { .. } => "Blob",
            Insn::String { .. } => "String",
            Insn::Variable { .. } => "Variable",

            // Null operations
            Insn::SoftNull { .. } => "SoftNull",
            Insn::ZeroOrNull { .. } => "ZeroOrNull",
            Insn::NullRow { .. } => "NullRow",

            // Subroutines
            Insn::BeginSubrtn { .. } => "BeginSubrtn",

            // Seek/Search
            Insn::Found { .. } => "Found",
            Insn::NotFound { .. } => "NotFound",
            Insn::NotExists { .. } => "NotExists",
            Insn::NoConflict { .. } => "NoConflict",
            Insn::IfNoHope { .. } => "IfNoHope",
            Insn::IfNullRow { .. } => "IfNullRow",

            // Index comparisons
            Insn::IdxGE { .. } => "IdxGE",
            Insn::IdxGT { .. } => "IdxGT",
            Insn::IdxLE { .. } => "IdxLE",
            Insn::IdxLT { .. } => "IdxLT",

            // Advanced cursor
            Insn::Sequence { .. } => "Sequence",
            Insn::SequenceTest { .. } => "SequenceTest",
            Insn::RowData { .. } => "RowData",
            Insn::DeferredSeek { .. } => "DeferredSeek",
            Insn::FinishSeek { .. } => "FinishSeek",
            Insn::SeekEnd { .. } => "SeekEnd",
            Insn::SeekHit { .. } => "SeekHit",
            Insn::SeekScan { .. } => "SeekScan",
            Insn::ColumnsUsed { .. } => "ColumnsUsed",
            Insn::OpenDup { .. } => "OpenDup",
            Insn::OpenAutoindex { .. } => "OpenAutoindex",
            Insn::OpenPseudo { .. } => "OpenPseudo",
            Insn::RowCell { .. } => "RowCell",

            // Sorter
            Insn::SorterOpen { .. } => "SorterOpen",
            Insn::SorterSort { .. } => "SorterSort",
            Insn::Sort { .. } => "Sort",
            Insn::SorterNext { .. } => "SorterNext",
            Insn::SorterData { .. } => "SorterData",
            Insn::SorterInsert { .. } => "SorterInsert",
            Insn::SorterCompare { .. } => "SorterCompare",
            Insn::ResetSorter { .. } => "ResetSorter",

            // Foreign keys
            Insn::FkCheck => "FkCheck",
            Insn::FkCounter { .. } => "FkCounter",
            Insn::FkIfZero { .. } => "FkIfZero",

            // Transactions
            Insn::Transaction { .. } => "Transaction",
            Insn::AutoCommit { .. } => "AutoCommit",
            Insn::Checkpoint { .. } => "Checkpoint",
            Insn::JournalMode { .. } => "JournalMode",
            Insn::Vacuum { .. } => "Vacuum",

            // Schema
            Insn::CreateBtree { .. } => "CreateBtree",
            Insn::LoadAnalysis { .. } => "LoadAnalysis",
            Insn::Destroy { .. } => "Destroy",
            Insn::Clear { .. } => "Clear",

            // Cookies
            Insn::ReadCookie { .. } => "ReadCookie",
            Insn::SetCookie { .. } => "SetCookie",

            // Statistics
            Insn::Count { .. } => "Count",
            Insn::MaxPgcnt { .. } => "MaxPgcnt",
            Insn::Pagecount { .. } => "Pagecount",

            // Virtual tables
            Insn::VBegin => "VBegin",

            Insn::Noop => "Noop",
            Insn::Explain => "Explain",

            // Subtype operations
            Insn::ClrSubtype { .. } => "ClrSubtype",
            Insn::GetSubtype { .. } => "GetSubtype",
            Insn::SetSubtype { .. } => "SetSubtype",

            // Cursor locking
            Insn::CursorLock { .. } => "CursorLock",
            Insn::CursorUnlock { .. } => "CursorUnlock",

            // Statement control
            Insn::Expire { .. } => "Expire",
            Insn::ResetCount => "ResetCount",

            // Vacuum
            Insn::IncrVacuum { .. } => "IncrVacuum",

            // Size estimation
            Insn::IfSizeBetween { .. } => "IfSizeBetween",
            Insn::IfEmpty { .. } => "IfEmpty",

            // Debug/tracing
            Insn::Abortable => "Abortable",
            Insn::Trace => "Trace",

            // Memory operations
            Insn::MemMax { .. } => "MemMax",
            Insn::OffsetLimit { .. } => "OffsetLimit",
            Insn::ReleaseReg { .. } => "ReleaseReg",

            // RowSet operations
            Insn::RowSetAdd { .. } => "RowSetAdd",
            Insn::RowSetRead { .. } => "RowSetRead",
            Insn::RowSetTest { .. } => "RowSetTest",

            // Bloom filter operations
            Insn::FilterAdd { .. } => "FilterAdd",
            Insn::Filter { .. } => "Filter",

            // Comparison
            Insn::ElseEq { .. } => "ElseEq",

            // Advanced comparison
            Insn::Permutation => "Permutation",
            Insn::Compare { .. } => "Compare",

            // Collation
            Insn::CollSeq { .. } => "CollSeq",

            // Advanced cursor
            Insn::ReopenIdx { .. } => "ReopenIdx",
            Insn::CursorHint { .. } => "CursorHint",

            // Table locking
            Insn::TableLock { .. } => "TableLock",

            // Integrity check

            // Triggers
            Insn::Raw { .. } => "Raw",
        }
    }
}

impl Insn {
    /// Why this instruction is malformed, if it is. [`finish`] rejects it
    /// with [`Error::InvalidInsn`] instead of letting SQLite read out of
    /// bounds.
    ///
    /// [`finish`]: crate::ProgramBuilder::finish
    /// [`Error::InvalidInsn`]: crate::Error::InvalidInsn
    pub fn invalid(&self) -> Option<&'static str> {
        match self {
            Insn::Affinity { affinities, .. } if affinities.is_empty() => {
                Some("needs at least one affinity")
            }
            Insn::AggStep {
                args,
                num_args,
                accum,
                ..
            }
            | Insn::AggInverse {
                args,
                num_args,
                accum,
                ..
            } if (*args..*args + *num_args).contains(accum) => {
                Some("uses one of its argument registers as the accumulator")
            }
            Insn::Function {
                args,
                num_args,
                dest,
                ..
            }
            | Insn::PureFunc {
                args,
                num_args,
                dest,
                ..
            } if (*args..*args + *num_args).contains(dest) => {
                Some("writes its result into one of its argument registers")
            }
            Insn::Copy { count, .. } | Insn::Move { count, .. } if *count < 1 => {
                Some("has a count below 1")
            }
            Insn::Copy { src, dest, .. } if src == dest => Some("copies registers onto themselves"),
            Insn::Move { src, dest, count } if src.0 < dest.0 + count && dest.0 < src.0 + count => {
                Some("moves between overlapping register ranges")
            }
            Insn::Variable { param, .. } if !(1..=MAX_VARIABLE_NUMBER).contains(param) => {
                Some("reads a parameter outside 1..=32766")
            }
            Insn::Init { .. } => Some(
                "is added by every program already (a second one stops SQLite resolving the labels before it)",
            ),
            Insn::AggValue { accum, dest, .. } if accum == dest => {
                Some("writes its value into the accumulator")
            }
            Insn::MakeRecord {
                count, affinities, ..
            } if affinities.len() > (*count).max(0) as usize => {
                Some("has more affinities than registers")
            }
            _ => None,
        }
    }
}

/// SQLite's limit on parameter numbers (`SQLITE_MAX_VARIABLE_NUMBER`); it
/// stores the parameter count in a 16-bit integer.
const MAX_VARIABLE_NUMBER: i32 = 32766;

/// The affinity string SQLite expects in P4: one character per affinity.
fn affinity_string(affinities: &[Affinity]) -> String {
    affinities.iter().map(|a| a.code() as char).collect()
}

/// Internal P4 representation for instruction emission
pub(crate) enum InsnP4 {
    Int(i32),
    String(String),
    /// Bytes whose length is in P1 (may include NUL)
    Bytes(Vec<u8>),
    /// A KeyInfo (P4_KEYINFO)
    KeyInfo(KeyInfo),
    /// An Index with no columns (P4_INDEX), for IdxDelete
    EmptyIndex,
}

/// Split 64 bits into (low 32, high 32), as SQLite's `LOWER32`/`UPPER32` do.
fn split64(v: u64) -> (i32, i32) {
    (v as u32 as i32, (v >> 32) as u32 as i32)
}

impl std::fmt::Display for Insn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_raw_opcode_values() {
        // SQLite 3.55.0 opcode values (src/constants_tests.rs checks them all)
        assert_eq!(RawOpcode::Integer as u8, 72);
        assert_eq!(RawOpcode::Add as u8, 107);
        assert_eq!(RawOpcode::Halt as u8, 71);
        assert_eq!(RawOpcode::ResultRow as u8, 85);
    }

    #[test]
    fn test_insn_operands() {
        let insn = Insn::Integer {
            value: 42,
            dest: Reg(1),
        };
        assert_eq!(insn.operands(), (42, 1, 0, 0));

        let insn = Insn::Add {
            lhs: Reg(1),
            rhs: Reg(2),
            dest: Reg(3),
        };
        assert_eq!(insn.operands(), (1, 2, 3, 0));

        // Test that Subtract swaps operands
        let insn = Insn::Subtract {
            lhs: Reg(1),
            rhs: Reg(2),
            dest: Reg(3),
        };
        assert_eq!(insn.operands(), (2, 1, 3, 0)); // P2-P1, so swap
    }

    #[test]
    fn test_insn_name() {
        assert_eq!(Insn::Halt.name(), "Halt");
        assert_eq!(
            Insn::Integer {
                value: 0,
                dest: Reg(1)
            }
            .name(),
            "Integer"
        );
    }
}
