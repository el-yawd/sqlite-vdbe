//! Property tests (ephyra): SQL functions called from a built program give
//! what SQLite's own SQL gives.
//!
//! - `scalar_functions_match_sql`: `Function` on random arguments equals
//!   `SELECT f(?1, ...)`, errors included. For `min`, `max` and `nullif`, a
//!   random collating sequence is set with `CollSeq` (SQL: `COLLATE` on the
//!   first argument); otherwise the crate adds a BINARY one.
//! - `aggregates_match_sql`: `AggStep` per row, then `AggFinal`, equals
//!   `SELECT agg(a[, b]) FROM t`.
//! - `window_aggregates_match_sql`: a frame of the last k rows slid with
//!   `AggStep` (add the new row), `AggInverse` (remove the one that left)
//!   and `AggValue` equals `agg(a) OVER (ROWS BETWEEN k-1 PRECEDING AND
//!   CURRENT ROW)`. (Not a fresh aggregate over the frame: SQLite's `sum`
//!   stays REAL once it has seen a non-integer, even after removing it.)

use ephyra::gens;
use ephyra::prelude::*;
use sqlite_vdbe::{Collation, Connection, Insn, ProgramBuilder, Reg, StepResult, Value as V};

// ---------------------------------------------------------------------------
// Values
// ---------------------------------------------------------------------------

fn value(g: &mut Source) -> V {
    match g.index(6) {
        0 => V::Null,
        1 => V::Integer(g.draw(&gens::int(-20i64..=20))),
        2 => V::Integer(g.draw(&gens::edges(i64::MIN..=i64::MAX))),
        3 => V::Real(g.draw(&gens::f64_range(-100.0..=100.0))),
        4 => V::Text(
            g.draw(&gens::pick_from(
                [
                    "", "a", "A", "a ", "Ab", "abc", " x ", "12", "-3.5", "é", "%s", "x%",
                ]
                .iter()
                .map(|s| s.to_string())
                .collect(),
            ))
            .clone(),
        ),
        _ => V::Blob(g.draw(&gens::vec(gens::int(0u8..=255)).len(0..=4))),
    }
}

fn load(b: &mut ProgramBuilder, v: &V, dest: Reg) {
    b.add(match v {
        V::Null => Insn::Null { dest, count: 0 },
        V::Integer(i) => Insn::Int64 { value: *i, dest },
        V::Real(r) => Insn::Real { value: *r, dest },
        V::Text(t) => Insn::String8 {
            value: t.clone(),
            dest,
        },
        V::Blob(v) => Insn::Blob {
            value: v.clone(),
            dest,
        },
    });
}

type Outcome = Result<V, Option<i32>>;

fn same(a: &Outcome, b: &Outcome) -> bool {
    match (a, b) {
        (Ok(V::Real(x)), Ok(V::Real(y))) => x.to_bits() == y.to_bits(),
        _ => a == b,
    }
}

fn step_one(p: &mut sqlite_vdbe::Program) -> Outcome {
    match p.step() {
        Ok(StepResult::Row) => Ok(p.column_value(0)),
        Ok(StepResult::Done) => panic!("no row"),
        Err(e) => Err(e.sqlite_code()),
    }
}

fn sql(conn: &Connection, sql: &str, params: &[V]) -> Outcome {
    let mut s = conn.prepare(sql).unwrap();
    for (i, v) in params.iter().enumerate() {
        s.bind(i as i32 + 1, v).unwrap();
    }
    step_one(&mut s)
}

fn exec(conn: &Connection, sql: &str, params: &[V]) {
    let mut s = conn.prepare(sql).unwrap();
    for (i, v) in params.iter().enumerate() {
        s.bind(i as i32 + 1, v).unwrap();
    }
    assert_eq!(s.step().unwrap(), StepResult::Done);
}

fn collation(g: &mut Source) -> Collation {
    [Collation::Binary, Collation::NoCase, Collation::RTrim][g.index(3)]
}

// ---------------------------------------------------------------------------
// Scalar functions
// ---------------------------------------------------------------------------

/// Deterministic built-in scalar functions and the argument counts tried.
const SCALARS: &[(&str, &[i32])] = &[
    ("abs", &[1]),
    ("length", &[1]),
    ("octet_length", &[1]),
    ("lower", &[1]),
    ("upper", &[1]),
    ("typeof", &[1]),
    ("hex", &[1]),
    ("quote", &[1]),
    ("unicode", &[1]),
    ("sign", &[1]),
    ("trim", &[1, 2]),
    ("ltrim", &[1, 2]),
    ("rtrim", &[1, 2]),
    ("round", &[1, 2]),
    ("substr", &[2, 3]),
    ("instr", &[2]),
    ("replace", &[3]),
    ("char", &[1, 2, 3]),
    ("concat", &[1, 2, 3]),
    ("concat_ws", &[2, 3]),
    ("glob", &[2]),
    ("like", &[2, 3]),
    ("max", &[2, 3]),
    ("min", &[2, 3]),
    ("nullif", &[2]),
    // Math functions (SQLITE_ENABLE_MATH_FUNCTIONS).
    ("acos", &[1]),
    ("acosh", &[1]),
    ("asin", &[1]),
    ("asinh", &[1]),
    ("atan", &[1]),
    ("atan2", &[2]),
    ("atanh", &[1]),
    ("ceil", &[1]),
    ("ceiling", &[1]),
    ("cos", &[1]),
    ("cosh", &[1]),
    ("degrees", &[1]),
    ("exp", &[1]),
    ("floor", &[1]),
    ("ln", &[1]),
    ("log", &[1, 2]),
    ("log10", &[1]),
    ("log2", &[1]),
    ("mod", &[2]),
    ("pi", &[0]),
    ("pow", &[2]),
    ("power", &[2]),
    ("radians", &[1]),
    ("sin", &[1]),
    ("sinh", &[1]),
    ("sqrt", &[1]),
    ("tan", &[1]),
    ("tanh", &[1]),
    ("trunc", &[1]),
];

/// The functions that read a collating sequence.
const COLLATED: &[&str] = &["max", "min", "nullif"];

#[derive(Clone, Debug, PartialEq)]
struct Call {
    name: &'static str,
    args: Vec<V>,
    collation: Collation,
}

fn call(g: &mut Source) -> Call {
    let (name, arities) = SCALARS[g.index(SCALARS.len())];
    let n = arities[g.index(arities.len())];
    Call {
        name,
        args: (0..n).map(|_| value(g)).collect(),
        collation: if COLLATED.contains(&name) {
            collation(g)
        } else {
            Collation::Binary
        },
    }
}

fn calls() -> BoxGen<Call> {
    call.boxed()
}

#[ephyra::test(gen = calls(), tests = 3000)]
fn scalar_functions_match_sql(c: Call) {
    let n = c.args.len() as i32;
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let (args, dest) = (b.alloc_registers(n), b.alloc_register());
    for (i, v) in c.args.iter().enumerate() {
        load(&mut b, v, args + i as i32);
    }
    if c.collation != Collation::Binary {
        b.add(Insn::CollSeq {
            dest: None,
            collation: c.collation,
        });
    }
    b.add(Insn::Function {
        name: c.name.into(),
        args,
        num_args: n,
        dest,
    });
    b.add(Insn::ResultRow {
        start: dest,
        count: 1,
    });
    b.add(Insn::Halt);
    let mut p = b.finish(1).unwrap();
    let got = step_one(&mut p);

    let marks: Vec<String> = (1..=n)
        .map(|i| {
            if i == 1 && c.collation != Collation::Binary {
                format!("?1 COLLATE {}", c.collation.name())
            } else {
                format!("?{i}")
            }
        })
        .collect();
    let q = format!("SELECT {}({})", c.name, marks.join(", "));
    let expected = sql(&Connection::open_in_memory().unwrap(), &q, &c.args);
    assert!(
        same(&got, &expected),
        "{q} with {:?}\n  program: {got:?}\n  SQL:     {expected:?}",
        c.args
    );
}

// ---------------------------------------------------------------------------
// Aggregates
// ---------------------------------------------------------------------------

/// Built-in aggregates and their argument counts.
const AGGREGATES: &[(&str, i32)] = &[
    ("count", 0),
    ("count", 1),
    ("sum", 1),
    ("total", 1),
    ("avg", 1),
    ("min", 1),
    ("max", 1),
    ("group_concat", 1),
    ("group_concat", 2),
    ("string_agg", 2),
];

#[derive(Clone, Debug, PartialEq)]
struct Agg {
    name: &'static str,
    num_args: i32,
    rows: Vec<[V; 2]>,
    collation: Collation,
}

fn agg(g: &mut Source) -> Agg {
    let (name, num_args) = AGGREGATES[g.index(AGGREGATES.len())];
    let rows = (0..g.int(0usize..=8))
        .map(|_| [value(g), value(g)])
        .collect();
    Agg {
        name,
        num_args,
        rows,
        collation: if COLLATED.contains(&name) {
            collation(g)
        } else {
            Collation::Binary
        },
    }
}

fn aggs() -> BoxGen<Agg> {
    agg.boxed()
}

#[ephyra::test(gen = aggs(), tests = 2000)]
fn aggregates_match_sql(c: Agg) {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let (args, accum) = (b.alloc_registers(2), b.alloc_register());
    b.add(Insn::Null {
        dest: accum,
        count: 0,
    });
    for row in &c.rows {
        load(&mut b, &row[0], args);
        load(&mut b, &row[1], args + 1);
        if c.collation != Collation::Binary {
            b.add(Insn::CollSeq {
                dest: None,
                collation: c.collation,
            });
        }
        b.add(Insn::AggStep {
            name: c.name.into(),
            args,
            num_args: c.num_args,
            accum,
        });
    }
    b.add(Insn::AggFinal {
        name: c.name.into(),
        num_args: c.num_args,
        accum,
    });
    b.add(Insn::ResultRow {
        start: accum,
        count: 1,
    });
    b.add(Insn::Halt);
    let mut p = b.finish(1).unwrap();
    let got = step_one(&mut p);

    let db = Connection::open_in_memory().unwrap();
    exec(&db, "CREATE TABLE t(a, b)", &[]);
    for row in &c.rows {
        exec(&db, "INSERT INTO t VALUES (?1, ?2)", row);
    }
    let a = if c.collation != Collation::Binary {
        format!("a COLLATE {}", c.collation.name())
    } else {
        "a".to_string()
    };
    let call = match c.num_args {
        0 => format!("{}(*)", c.name),
        1 => format!("{}({a})", c.name),
        _ => format!("{}({a}, b)", c.name),
    };
    let q = format!("SELECT {call} FROM t ORDER BY rowid");
    let expected = sql(&db, &q, &[]);
    assert!(
        same(&got, &expected),
        "{q} over {:?}\n  program: {got:?}\n  SQL:     {expected:?}",
        c.rows
    );
}

// ---------------------------------------------------------------------------
// Window aggregates
// ---------------------------------------------------------------------------

const WINDOW_AGGREGATES: &[&str] = &["count", "sum", "total", "avg", "group_concat"];

/// A frame of the last `width` rows, slid over `rows`.
#[derive(Clone, Debug, PartialEq)]
struct Win {
    name: &'static str,
    width: usize,
    rows: Vec<V>,
}

fn small(g: &mut Source) -> V {
    match g.index(3) {
        0 => V::Null,
        1 => V::Integer(g.draw(&gens::int(-100i64..=100))),
        _ => V::Text(["a", "bc", "", "7"][g.index(4)].to_string()),
    }
}

fn win(g: &mut Source) -> Win {
    Win {
        name: WINDOW_AGGREGATES[g.index(WINDOW_AGGREGATES.len())],
        width: g.int(1usize..=4),
        rows: (0..g.int(0usize..=10)).map(|_| small(g)).collect(),
    }
}

fn wins() -> BoxGen<Win> {
    win.boxed()
}

/// Per row: `AggStep` it, `AggInverse` the row that left the frame, then
/// `AggValue`. SQL: the same frame as a window function.
#[ephyra::test(gen = wins(), tests = 2000)]
fn window_aggregates_match_sql(c: Win) {
    let n = c.rows.len();
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let rows = b.alloc_registers(n.max(1) as i32);
    let (accum, out) = (b.alloc_register(), b.alloc_register());
    b.add(Insn::Null {
        dest: accum,
        count: 0,
    });
    for (i, v) in c.rows.iter().enumerate() {
        let reg = rows + i as i32;
        load(&mut b, v, reg);
        b.add(Insn::AggStep {
            name: c.name.into(),
            args: reg,
            num_args: 1,
            accum,
        });
        if i >= c.width {
            b.add(Insn::AggInverse {
                name: c.name.into(),
                args: reg + -(c.width as i32),
                num_args: 1,
                accum,
            });
        }
        b.add(Insn::AggValue {
            name: c.name.into(),
            num_args: 1,
            accum,
            dest: out,
        });
        b.add(Insn::ResultRow {
            start: out,
            count: 1,
        });
    }
    b.add(Insn::Halt);
    let mut p = b.finish(1).unwrap();
    let mut got: Vec<Outcome> = Vec::new();
    loop {
        match p.step() {
            Ok(StepResult::Row) => got.push(Ok(p.column_value(0))),
            Ok(StepResult::Done) => break,
            Err(e) => {
                got.push(Err(e.sqlite_code()));
                break;
            }
        }
    }

    let db = Connection::open_in_memory().unwrap();
    exec(&db, "CREATE TABLE t(a)", &[]);
    for v in &c.rows {
        exec(&db, "INSERT INTO t VALUES (?1)", std::slice::from_ref(v));
    }
    let q = format!(
        "SELECT {}(a) OVER (ORDER BY rowid ROWS BETWEEN {} PRECEDING AND CURRENT ROW) \
         FROM t ORDER BY rowid",
        c.name,
        c.width - 1
    );
    let mut s = db.prepare(&q).unwrap();
    let mut expected: Vec<Outcome> = Vec::new();
    loop {
        match s.step() {
            Ok(StepResult::Row) => expected.push(Ok(s.column_value(0))),
            Ok(StepResult::Done) => break,
            Err(e) => {
                expected.push(Err(e.sqlite_code()));
                break;
            }
        }
    }
    assert_eq!(got.len(), expected.len(), "{q}: {got:?} vs {expected:?}");
    for (i, (g, e)) in got.iter().zip(&expected).enumerate() {
        assert!(
            same(g, e),
            "{q}, row {i}, over {:?}\n  program: {g:?}\n  SQL:     {e:?}",
            c.rows
        );
    }
}
