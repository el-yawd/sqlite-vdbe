//! Property tests (ephyra) that check hand-built programs against SQLite's own
//! SQL compiler, run on the same bundled SQLite.
//!
//! - `expressions_match_sql`: an expression tree built from `Insn`s computes
//!   exactly what `SELECT <the same expression>` computes, with every leaf
//!   bound as a `?N` parameter. Each binary `Insn` is documented as
//!   `lhs <op> rhs` (the crate swaps operands where SQLite's opcode puts P2
//!   first).
//! - `comparisons_match_sql`: `Eq`..`Ge` jump exactly when SQL says the
//!   comparison is true, under the documented `CmpFlags` NULL rules.
//! - `loaded_values_round_trip` / `bound_values_round_trip`: a value loaded
//!   with an `Insn` or bound with `bind` reads back unchanged.
//! - `affinity_matches_column_affinity` / `make_record_affinity_matches_column_affinity`:
//!   `Affinity`, and `MakeRecord` with affinities, convert each value exactly
//!   as storing it in a column with that affinity does.
//!
//! Budget: `EPHYRA_TESTS`, `EPHYRA_BUDGET_MS`, `EPHYRA_SEED`. Reproduce a
//! failure with the `EPHYRA_REPLAY=...` line from its report.

use ephyra::prelude::*;
use ephyra::{Arbitrary, gens};
use sqlite_vdbe::{Affinity, CmpFlags, Connection, Insn, ProgramBuilder, StepResult, Value as V};

// ---------------------------------------------------------------------------
// Generators
// ---------------------------------------------------------------------------

/// Integers biased to the boundaries where SQLite's arithmetic changes
/// behaviour (overflow to REAL, 32-bit splits in `Int64`).
fn ints() -> BoxGen<i64> {
    gens::frequency(vec![
        (3, gens::int(-10i64..=10).boxed()),
        (2, gens::edges(i64::MIN..=i64::MAX).boxed()),
        (
            2,
            gens::pick_from(vec![
                i32::MAX as i64,
                i32::MIN as i64,
                i32::MAX as i64 + 1,
                u32::MAX as i64,
                1 << 32,
                -(1 << 32),
                1 << 53,
                (1 << 53) + 1,
                63,
                64,
                -64,
            ])
            .boxed(),
        ),
        (2, gens::int(i64::MIN..=i64::MAX).boxed()),
    ])
    .boxed()
}

fn reals() -> BoxGen<f64> {
    gens::frequency(vec![
        (3, gens::f64_range(-1000.0..=1000.0).boxed()),
        (
            3,
            gens::pick_from(vec![
                0.0,
                -0.0,
                0.5,
                -1.5,
                1.0,
                3.0,
                1e308,
                -1e308,
                f64::MIN_POSITIVE,
                5e-324,
                f64::INFINITY,
                f64::NEG_INFINITY,
                9.223372036854776e18,
                -9.223372036854776e18,
            ])
            .boxed(),
        ),
        (2, gens::f64_bits().boxed()),
    ])
    .boxed()
}

/// Text that SQLite may treat as a number, plus arbitrary strings.
fn texts() -> BoxGen<String> {
    gens::frequency(vec![
        (
            3,
            gens::pick_from(
                [
                    "",
                    "0",
                    "1",
                    "-1",
                    "12",
                    " 7 ",
                    "1.5",
                    "-2.5e3",
                    "1e400",
                    "0x10",
                    "abc",
                    "12abc",
                    "9223372036854775807",
                    "9223372036854775808",
                    "-9223372036854775809",
                    "NaN",
                    "inf",
                    "é",
                    "a\0b",
                ]
                .iter()
                .map(|s| s.to_string())
                .collect(),
            )
            .boxed(),
        ),
        (2, gens::string_len(gens::char(), 0..=8).boxed()),
    ])
    .boxed()
}

/// A leaf value. Ints carry which instruction loads them.
#[derive(Clone, Debug, PartialEq, Arbitrary)]
enum Lit {
    Null,
    /// Loaded with `Integer` when it fits in 32 bits and `small` is set,
    /// otherwise with `Int64`.
    Int(#[ephyra(gen = ints())] i64, bool),
    Real(#[ephyra(gen = reals())] f64),
    Text(#[ephyra(gen = texts())] String),
}

impl Lit {
    fn value(&self) -> V {
        match self {
            Lit::Null => V::Null,
            Lit::Int(i, _) => V::Integer(*i),
            Lit::Real(r) => V::Real(*r),
            Lit::Text(t) => V::Text(t.clone()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Arbitrary)]
enum BinOp {
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
    Concat,
    BitAnd,
    BitOr,
    ShiftLeft,
    ShiftRight,
    And,
    Or,
}

impl BinOp {
    fn sql(self) -> &'static str {
        match self {
            BinOp::Add => "+",
            BinOp::Subtract => "-",
            BinOp::Multiply => "*",
            BinOp::Divide => "/",
            BinOp::Remainder => "%",
            BinOp::Concat => "||",
            BinOp::BitAnd => "&",
            BinOp::BitOr => "|",
            BinOp::ShiftLeft => "<<",
            BinOp::ShiftRight => ">>",
            BinOp::And => "AND",
            BinOp::Or => "OR",
        }
    }

    fn insn(self, lhs: i32, rhs: i32, dest: i32) -> Insn {
        match self {
            BinOp::Add => Insn::Add { lhs, rhs, dest },
            BinOp::Subtract => Insn::Subtract { lhs, rhs, dest },
            BinOp::Multiply => Insn::Multiply { lhs, rhs, dest },
            BinOp::Divide => Insn::Divide { lhs, rhs, dest },
            BinOp::Remainder => Insn::Remainder { lhs, rhs, dest },
            BinOp::Concat => Insn::Concat { lhs, rhs, dest },
            BinOp::BitAnd => Insn::BitAnd { lhs, rhs, dest },
            BinOp::BitOr => Insn::BitOr { lhs, rhs, dest },
            BinOp::ShiftLeft => Insn::ShiftLeft { lhs, rhs, dest },
            BinOp::ShiftRight => Insn::ShiftRight { lhs, rhs, dest },
            BinOp::And => Insn::And { lhs, rhs, dest },
            BinOp::Or => Insn::Or { lhs, rhs, dest },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Arbitrary)]
enum UnOp {
    Not,
    BitNot,
    CastBlob,
    CastText,
    CastNumeric,
    CastInteger,
    CastReal,
}

#[derive(Clone, Debug, PartialEq)]
enum Expr {
    Lit(Lit),
    Un(UnOp, Box<Expr>),
    Bin(BinOp, Box<Expr>, Box<Expr>),
}

/// A leaf for the SQL-oracle properties: no NaN (SQLite has no NaN; it binds
/// as NULL, and `loaded_values_round_trip` covers it).
fn sql_lit(g: &mut Source) -> Lit {
    match g.draw(&ephyra::any::<Lit>()) {
        Lit::Real(r) if r.is_nan() => Lit::Real(0.0),
        l => l,
    }
}

fn sql_lits() -> BoxGen<Lit> {
    sql_lit.boxed()
}

fn expr_at(g: &mut Source, depth: usize) -> Expr {
    if depth == 0 || g.bool_with(0.3) {
        return Expr::Lit(sql_lit(g));
    }
    if g.bool_with(0.25) {
        let op = g.draw(&ephyra::any::<UnOp>());
        Expr::Un(op, Box::new(expr_at(g, depth - 1)))
    } else {
        let op = g.draw(&ephyra::any::<BinOp>());
        let l = expr_at(g, depth - 1);
        let r = expr_at(g, depth - 1);
        Expr::Bin(op, Box::new(l), Box::new(r))
    }
}

/// A node shrinks to one of its children, then each child shrinks in place.
#[ephyra::shrinker]
fn shrink_expr(e: &Expr) -> Vec<Expr> {
    match e {
        Expr::Lit(_) => Vec::new(),
        Expr::Un(op, a) => {
            let mut out = vec![(**a).clone()];
            out.extend(
                shrink_expr(a)
                    .into_iter()
                    .map(|a| Expr::Un(*op, Box::new(a))),
            );
            out
        }
        Expr::Bin(op, a, b) => {
            let mut out = vec![(**a).clone(), (**b).clone()];
            out.extend(
                shrink_expr(a)
                    .into_iter()
                    .map(|a| Expr::Bin(*op, Box::new(a), b.clone())),
            );
            out.extend(
                shrink_expr(b)
                    .into_iter()
                    .map(|b| Expr::Bin(*op, a.clone(), Box::new(b))),
            );
            out
        }
    }
}

fn exprs() -> BoxGen<Expr> {
    (|g: &mut Source| expr_at(g, 5))
        .with_shrink(shrink_expr)
        .boxed()
}

// ---------------------------------------------------------------------------
// Building and running
// ---------------------------------------------------------------------------

/// Emit `lit` into `dest`.
fn load(b: &mut ProgramBuilder, lit: &Lit, dest: i32) {
    match lit {
        Lit::Null => {
            b.add(Insn::Null { dest, count: 0 });
        }
        Lit::Int(i, small) => {
            if *small && i32::try_from(*i).is_ok() {
                b.add(Insn::Integer {
                    value: *i as i32,
                    dest,
                });
            } else {
                b.add(Insn::Int64 { value: *i, dest });
            }
        }
        Lit::Real(r) => {
            b.add(Insn::Real { value: *r, dest });
        }
        Lit::Text(t) => {
            b.add(Insn::String8 {
                value: t.clone(),
                dest,
            });
        }
    }
}

/// Emit `e` into a fresh register and return it. Leaves are appended to
/// `params` in the order their `?N` appears in the SQL.
fn emit(b: &mut ProgramBuilder, e: &Expr, sql: &mut String, params: &mut Vec<V>) -> i32 {
    let dest = b.alloc_register();
    match e {
        Expr::Lit(l) => {
            params.push(l.value());
            sql.push_str(&format!("?{}", params.len()));
            load(b, l, dest);
        }
        Expr::Un(op, inner) => {
            let (pre, post, cast) = match op {
                UnOp::Not => ("(NOT ", ")", None),
                UnOp::BitNot => ("(~", ")", None),
                UnOp::CastBlob => ("CAST(", " AS BLOB)", Some(Affinity::Blob)),
                UnOp::CastText => ("CAST(", " AS TEXT)", Some(Affinity::Text)),
                UnOp::CastNumeric => ("CAST(", " AS NUMERIC)", Some(Affinity::Numeric)),
                UnOp::CastInteger => ("CAST(", " AS INTEGER)", Some(Affinity::Integer)),
                UnOp::CastReal => ("CAST(", " AS REAL)", Some(Affinity::Real)),
            };
            sql.push_str(pre);
            let src = emit(b, inner, sql, params);
            sql.push_str(post);
            match (op, cast) {
                (UnOp::Not, _) => {
                    b.add(Insn::Not { src, dest });
                }
                (UnOp::BitNot, _) => {
                    b.add(Insn::BitNot { src, dest });
                }
                (_, Some(aff)) => {
                    // Cast works in place: cast a copy so `src` stays intact.
                    b.add(Insn::Copy {
                        src,
                        dest,
                        count: 0,
                    });
                    b.add(Insn::Cast {
                        src: dest,
                        affinity: aff.code() as i32,
                    });
                }
                _ => unreachable!(),
            }
        }
        Expr::Bin(op, l, r) => {
            sql.push('(');
            let lhs = emit(b, l, sql, params);
            sql.push_str(&format!(" {} ", op.sql()));
            let rhs = emit(b, r, sql, params);
            sql.push(')');
            b.add(op.insn(lhs, rhs, dest));
        }
    }
    dest
}

/// The first column of the first row, or the error code.
type Outcome = Result<V, Option<i32>>;

fn run_built(e: &Expr) -> (Outcome, String, Vec<V>) {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let mut sql = String::from("SELECT ");
    let mut params = Vec::new();
    let r = emit(&mut b, e, &mut sql, &mut params);
    b.add(Insn::ResultRow { start: r, count: 1 });
    b.add(Insn::Halt);
    let mut p = b.finish(1).unwrap();
    let out = match p.step() {
        Ok(StepResult::Row) => Ok(p.column_value(0)),
        Ok(StepResult::Done) => panic!("no row"),
        Err(err) => Err(err.sqlite_code()),
    };
    (out, sql, params)
}

fn run_sql(sql: &str, params: &[V]) -> Outcome {
    let conn = Connection::open_in_memory().unwrap();
    let mut s = conn.prepare(sql).unwrap();
    for (i, v) in params.iter().enumerate() {
        s.bind(i as i32 + 1, v).unwrap();
    }
    match s.step() {
        Ok(StepResult::Row) => Ok(s.column_value(0)),
        Ok(StepResult::Done) => panic!("no row"),
        Err(err) => Err(err.sqlite_code()),
    }
}

/// Equal values, with REALs compared bit for bit (so `-0.0 != 0.0`).
fn same(a: &Outcome, b: &Outcome) -> bool {
    match (a, b) {
        (Ok(V::Real(x)), Ok(V::Real(y))) => {
            x.to_bits() == y.to_bits() || (x.is_nan() && y.is_nan())
        }
        _ => a == b,
    }
}

// ---------------------------------------------------------------------------
// Properties
// ---------------------------------------------------------------------------

#[ephyra::test(gen = exprs(), tests = 3000)]
fn expressions_match_sql(e: Expr) {
    // SQLite never holds a NaN in a register (sqlite3_bind_double turns it
    // into NULL); `loaded_values_round_trip` covers NaN on its own.
    let (built, sql, params) = run_built(&e);
    let expected = run_sql(&sql, &params);
    assert!(
        same(&built, &expected),
        "{sql} with {params:?}\n  built program: {built:?}\n  SQL:           {expected:?}"
    );
}

#[derive(Clone, Copy, Debug, PartialEq, Arbitrary)]
enum CmpOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Clone, Copy, Debug, PartialEq, Arbitrary)]
enum NullRule {
    /// Default: a NULL operand falls through.
    FallThrough,
    JumpIfNull,
    /// `NULLEQ` (Eq and Ne only).
    NullEq,
}

#[ephyra::test(tests = 3000)]
fn comparisons_match_sql(
    op: CmpOp,
    rule: NullRule,
    blob_affinity: bool,
    #[ephyra(gen = sql_lits())] l: Lit,
    #[ephyra(gen = sql_lits())] r: Lit,
) {
    // NULLEQ is only defined for Eq and Ne.
    let rule = match (rule, op) {
        (NullRule::NullEq, CmpOp::Eq | CmpOp::Ne)
        | (NullRule::FallThrough | NullRule::JumpIfNull, _) => rule,
        (NullRule::NullEq, _) => NullRule::JumpIfNull,
    };
    let mut flags = CmpFlags::new();
    if blob_affinity {
        flags = flags.with_affinity(Affinity::Blob);
    }
    match rule {
        NullRule::FallThrough => {}
        NullRule::JumpIfNull => flags = flags.jump_if_null(),
        NullRule::NullEq => flags = flags.null_eq(),
    }

    // Built: out = 0; if l <op> r goto taken; goto end; taken: out = 1.
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let (lr, rr, out) = (b.alloc_register(), b.alloc_register(), b.alloc_register());
    load(&mut b, &l, lr);
    load(&mut b, &r, rr);
    b.add(Insn::Integer {
        value: 0,
        dest: out,
    });
    let taken = b.make_label();
    let end = b.make_label();
    let (lhs, rhs, target) = (lr, rr, taken);
    b.add(match op {
        CmpOp::Eq => Insn::Eq {
            lhs,
            rhs,
            target,
            flags,
        },
        CmpOp::Ne => Insn::Ne {
            lhs,
            rhs,
            target,
            flags,
        },
        CmpOp::Lt => Insn::Lt {
            lhs,
            rhs,
            target,
            flags,
        },
        CmpOp::Le => Insn::Le {
            lhs,
            rhs,
            target,
            flags,
        },
        CmpOp::Gt => Insn::Gt {
            lhs,
            rhs,
            target,
            flags,
        },
        CmpOp::Ge => Insn::Ge {
            lhs,
            rhs,
            target,
            flags,
        },
    });
    b.add(Insn::Goto { target: end });
    b.resolve_label(taken);
    b.add(Insn::Integer {
        value: 1,
        dest: out,
    });
    b.resolve_label(end);
    b.add(Insn::ResultRow {
        start: out,
        count: 1,
    });
    b.add(Insn::Halt);
    let mut p = b.finish(1).unwrap();
    assert_eq!(p.step().unwrap(), StepResult::Row);
    let jumped = p.column_int(0) == 1;

    // SQL: bound parameters have no affinity, the same as BLOB affinity.
    let sym = match op {
        CmpOp::Eq => "=",
        CmpOp::Ne => "<>",
        CmpOp::Lt => "<",
        CmpOp::Le => "<=",
        CmpOp::Gt => ">",
        CmpOp::Ge => ">=",
    };
    let sql = match (rule, op) {
        (NullRule::FallThrough, _) => format!("SELECT coalesce(?1 {sym} ?2, 0)"),
        (NullRule::JumpIfNull, _) => format!("SELECT coalesce(?1 {sym} ?2, 1)"),
        (NullRule::NullEq, CmpOp::Eq) => "SELECT ?1 IS ?2".to_string(),
        (NullRule::NullEq, _) => "SELECT ?1 IS NOT ?2".to_string(),
    };
    let expected = run_sql(&sql, &[l.value(), r.value()]);
    assert_eq!(
        Ok(V::Integer(jumped as i64)),
        expected,
        "{op:?} {rule:?} blob_affinity={blob_affinity} on {l:?}, {r:?} ({sql})"
    );
}

#[ephyra::test(tests = 3000)]
fn loaded_values_round_trip(l: Lit) {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let r = b.alloc_register();
    load(&mut b, &l, r);
    b.add(Insn::ResultRow { start: r, count: 1 });
    b.add(Insn::Halt);
    let mut p = b.finish(1).unwrap();
    assert_eq!(p.step().unwrap(), StepResult::Row);
    let got = Ok(p.column_value(0));
    // SQLite has no NaN: it reads back as NULL, as sqlite3_bind_double does.
    let expected = match &l {
        Lit::Real(x) if x.is_nan() => Ok(V::Null),
        _ => Ok(l.value()),
    };
    assert!(same(&got, &expected), "loaded {l:?}, read back {got:?}");
}

#[derive(Clone, Debug, PartialEq, Arbitrary)]
enum Bound {
    Lit(Lit),
    Blob(#[ephyra(gen = gens::vec(gens::int(0u8..=255)).len(0..=16))] Vec<u8>),
}

#[ephyra::test(tests = 3000)]
fn bound_values_round_trip(v: Bound) {
    let value = match &v {
        Bound::Lit(l) => l.value(),
        Bound::Blob(b) => V::Blob(b.clone()),
    };
    let got = run_sql("SELECT ?1", std::slice::from_ref(&value));
    let expected = match &value {
        V::Real(x) if x.is_nan() => Ok(V::Null),
        _ => Ok(value.clone()),
    };
    assert!(same(&got, &expected), "bound {value:?}, read back {got:?}");
}

// ---------------------------------------------------------------------------
// Affinity
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Arbitrary)]
enum Aff {
    None,
    Blob,
    Text,
    Numeric,
    Integer,
    Real,
    FlexNum,
}

impl Aff {
    fn affinity(self) -> Affinity {
        match self {
            Aff::None => Affinity::None,
            Aff::Blob => Affinity::Blob,
            Aff::Text => Affinity::Text,
            Aff::Numeric => Affinity::Numeric,
            Aff::Integer => Affinity::Integer,
            Aff::Real => Affinity::Real,
            Aff::FlexNum => Affinity::FlexNum,
        }
    }

    /// The column type with this affinity. NONE converts nothing, like BLOB.
    /// FLEXNUM has no column type: it converts like NUMERIC, except that a
    /// REAL stays REAL (see `expected_column`).
    fn column_type(self) -> &'static str {
        match self {
            Aff::None | Aff::Blob => "BLOB",
            Aff::Text => "TEXT",
            Aff::Numeric | Aff::FlexNum => "NUMERIC",
            Aff::Integer => "INTEGER",
            Aff::Real => "REAL",
        }
    }
}

/// A value to convert, and the affinity to convert it with. A blob is
/// made from text with `CAST(... AS BLOB)`, so its bytes are valid UTF-8.
#[derive(Clone, Debug, PartialEq)]
struct Cell {
    value: Bound,
    aff: Aff,
}

fn cell(g: &mut Source) -> Cell {
    let value = if g.bool_with(0.15) {
        Bound::Blob(g.draw(&texts()).into_bytes())
    } else {
        Bound::Lit(sql_lit(g))
    };
    Cell {
        value,
        aff: g.draw(&ephyra::any::<Aff>()),
    }
}

fn rows() -> BoxGen<Vec<Cell>> {
    gens::vec(cell.boxed()).len(1..=6).boxed()
}

impl Bound {
    fn value(&self) -> V {
        match self {
            Bound::Lit(l) => l.value(),
            Bound::Blob(b) => V::Blob(b.clone()),
        }
    }
}

/// Load `cells` into consecutive registers from `start`.
fn load_cells(b: &mut ProgramBuilder, cells: &[Cell], start: i32) {
    for (i, c) in cells.iter().enumerate() {
        let dest = start + i as i32;
        match &c.value {
            Bound::Lit(l) => load(b, l, dest),
            Bound::Blob(v) => {
                let text = String::from_utf8(v.clone()).unwrap();
                load(b, &Lit::Text(text), dest);
                b.add(Insn::Cast {
                    src: dest,
                    affinity: Affinity::Blob.code() as i32,
                });
            }
        }
    }
}

/// Step once and read `n` columns.
fn run_program(mut p: sqlite_vdbe::Program, n: usize) -> Vec<Outcome> {
    match p.step() {
        Ok(StepResult::Row) => (0..n as i32).map(|i| Ok(p.column_value(i))).collect(),
        Ok(StepResult::Done) => panic!("no row"),
        Err(err) => vec![Err(err.sqlite_code()); n],
    }
}

/// Store each value in a column with its affinity and read the row back.
fn expected_columns(cells: &[Cell]) -> Vec<Outcome> {
    let cols: Vec<String> = cells
        .iter()
        .enumerate()
        .map(|(i, c)| format!("c{i} {}", c.aff.column_type()))
        .collect();
    let conn = Connection::open_in_memory().unwrap();
    let mut create = conn
        .prepare(&format!("CREATE TABLE t({})", cols.join(", ")))
        .unwrap();
    assert_eq!(create.step().unwrap(), StepResult::Done);
    let marks: Vec<String> = (1..=cells.len()).map(|i| format!("?{i}")).collect();
    let mut insert = conn
        .prepare(&format!("INSERT INTO t VALUES({})", marks.join(", ")))
        .unwrap();
    for (i, c) in cells.iter().enumerate() {
        insert.bind(i as i32 + 1, &c.value.value()).unwrap();
    }
    assert_eq!(insert.step().unwrap(), StepResult::Done);
    let p = conn.prepare("SELECT * FROM t").unwrap();
    let mut out = run_program(p, cells.len());
    for (o, c) in out.iter_mut().zip(cells) {
        if let (Aff::FlexNum, V::Real(_)) = (c.aff, c.value.value()) {
            *o = Ok(c.value.value());
        }
    }
    out
}

fn assert_same_columns(what: &str, cells: &[Cell], got: &[Outcome], expected: &[Outcome]) {
    for (i, c) in cells.iter().enumerate() {
        assert!(
            same(&got[i], &expected[i]),
            "{what}: {:?} with affinity {:?} (register {i} of {cells:?})\n  \
             built program: {:?}\n  column:        {:?}",
            c.value,
            c.aff,
            got[i],
            expected[i]
        );
    }
}

#[ephyra::test(gen = rows(), tests = 3000)]
fn affinity_matches_column_affinity(cells: Vec<Cell>) {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let start = b.alloc_registers(cells.len() as i32);
    load_cells(&mut b, &cells, start);
    b.add(Insn::Affinity {
        start,
        affinities: cells.iter().map(|c| c.aff.affinity()).collect(),
    });
    b.add(Insn::ResultRow {
        start,
        count: cells.len() as i32,
    });
    b.add(Insn::Halt);
    let p = b.finish(cells.len() as u16).unwrap();
    let got = run_program(p, cells.len());
    assert_same_columns("Affinity", &cells, &got, &expected_columns(&cells));
}

/// `MakeRecord` with affinities, stored in an ephemeral table and read back
/// with `Column`. Like SQLite's own programs, a REAL column is read with
/// `RealAffinity` after `Column`, since `MakeRecord` stores an integral REAL
/// as an integer. `prefix` affinities are given; the rest are BLOB.
#[ephyra::test(tests = 3000)]
fn make_record_affinity_matches_column_affinity(
    #[ephyra(gen = rows())] cells: Vec<Cell>,
    #[ephyra(gen = gens::int(0usize..=6))] prefix: usize,
) {
    let prefix = prefix.min(cells.len());
    let mut cells = cells;
    for c in &mut cells[prefix..] {
        c.aff = Aff::Blob;
    }
    let n = cells.len() as i32;
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let cursor = b.alloc_cursor();
    let start = b.alloc_registers(n);
    let (record, rowid) = (b.alloc_register(), b.alloc_register());
    let out = b.alloc_registers(n);
    load_cells(&mut b, &cells, start);
    b.add(Insn::OpenEphemeral {
        cursor,
        num_columns: n,
    });
    b.add(Insn::MakeRecord {
        start,
        count: n,
        dest: record,
        affinities: cells[..prefix].iter().map(|c| c.aff.affinity()).collect(),
    });
    b.add(Insn::NewRowid {
        cursor,
        dest: rowid,
        prev_rowid: 0,
    });
    b.add(Insn::Insert {
        cursor,
        data: record,
        rowid,
    });
    let empty = b.make_label();
    b.add(Insn::Rewind {
        cursor,
        target: empty,
    });
    for (i, c) in cells.iter().enumerate() {
        b.add(Insn::Column {
            cursor,
            column: i as i32,
            dest: out + i as i32,
        });
        if c.aff == Aff::Real {
            b.add(Insn::RealAffinity {
                src: out + i as i32,
            });
        }
    }
    b.add(Insn::ResultRow {
        start: out,
        count: n,
    });
    b.resolve_label(empty);
    b.add(Insn::Halt);
    let p = b.finish(n as u16).unwrap();
    let got = run_program(p, cells.len());
    assert_same_columns("MakeRecord", &cells, &got, &expected_columns(&cells));
}
