//! Property test (ephyra): `HaltIfNull` halts at the first check whose
//! register is NULL, with that check's error code and message, and is a
//! no-op on any other value.

use ephyra::gens;
use ephyra::prelude::*;
use sqlite_vdbe::{Connection, Error, Insn, StepResult, Value as V};

/// SQLITE_ERROR, SQLITE_ABORT, SQLITE_CONSTRAINT, SQLITE_CONSTRAINT_NOTNULL.
const CODES: [i32; 4] = [1, 4, 19, 1299];

#[derive(Clone, Debug, PartialEq)]
struct Check {
    reg: usize,
    code: i32,
    on_error: i32,
    message: String,
}

#[derive(Clone, Debug, PartialEq)]
struct Case {
    /// Each register is NULL or an integer.
    values: Vec<Option<i64>>,
    checks: Vec<Check>,
}

fn case(g: &mut Source) -> Case {
    let n = g.int(1usize..=4);
    let values = (0..n)
        .map(|_| {
            if g.bool() {
                None
            } else {
                Some(g.draw(&gens::int(-5i64..=5)))
            }
        })
        .collect();
    let checks = (0..g.int(0usize..=4))
        .map(|_| Check {
            reg: g.index(n),
            code: CODES[g.index(CODES.len())],
            on_error: g.int(1i32..=3),
            message: ["", "x", "NOT NULL constraint failed: t.a", "boom"][g.index(4)].to_string(),
        })
        .collect();
    Case { values, checks }
}

fn cases() -> BoxGen<Case> {
    case.boxed()
}

#[ephyra::test(gen = cases(), tests = 3000)]
fn halt_if_null_halts_on_the_first_null(c: Case) {
    let n = c.values.len() as i32;
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let start = b.alloc_registers(n);
    for (i, v) in c.values.iter().enumerate() {
        let dest = start + i as i32;
        b.add(match v {
            None => Insn::Null { dest, count: 0 },
            Some(x) => Insn::Int64 { value: *x, dest },
        });
    }
    for ch in &c.checks {
        b.add(Insn::HaltIfNull {
            src: start + ch.reg as i32,
            error_code: ch.code,
            on_error: ch.on_error,
            message: ch.message.clone(),
        });
    }
    b.add(Insn::ResultRow { start, count: n });
    b.add(Insn::Halt);
    let mut p = b.finish(n as u16).unwrap();
    let got = p.step();

    match c.checks.iter().find(|ch| c.values[ch.reg].is_none()) {
        Some(ch) => match got {
            Err(Error::Sqlite { code, message }) => {
                // step returns the primary code (extended codes are off).
                assert_eq!(code, ch.code & 0xff, "{c:?}");
                assert_eq!(message.as_deref(), Some(ch.message.as_str()), "{c:?}");
            }
            other => panic!("expected the halt of {ch:?}, got {other:?} ({c:?})"),
        },
        None => {
            assert_eq!(got.unwrap(), StepResult::Row, "{c:?}");
            let row: Vec<V> = (0..n).map(|i| p.column_value(i)).collect();
            let expected: Vec<V> = c
                .values
                .iter()
                .map(|v| v.map_or(V::Null, V::Integer))
                .collect();
            assert_eq!(row, expected);
        }
    }
}
