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
/// as NULL) and no NUL in text (`String8` can't load one yet; it loads NULL,
/// see `loaded_values_round_trip`). Both are covered by the round trips.
fn sql_lit(g: &mut Source) -> Lit {
    match g.draw(&ephyra::any::<Lit>()) {
        Lit::Real(r) if r.is_nan() => Lit::Real(0.0),
        Lit::Text(t) if t.contains('\0') => Lit::Text(t.replace('\0', "")),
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

// Fails until String8 can load text with a NUL: it loads NULL instead,
// because the P4 string is dropped when it isn't a valid C string.
#[ephyra::test(tests = 3000)]
#[ignore = "bug: String8 with a NUL byte loads NULL"]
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

// Fails until column_value reads a zero-length BLOB as an empty blob:
// sqlite3_column_blob returns a NULL pointer for it, which becomes Value::Null.
#[ephyra::test(tests = 3000)]
#[ignore = "bug: an empty blob reads back as NULL"]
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
