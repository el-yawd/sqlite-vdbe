//! Property test (ephyra): `Variable` reads the values bound with
//! `Program::bind`, against a model of SQLite's parameter array.
//!
//! The program has as many parameters as the highest `Variable` P1 (as a
//! parsed statement has as many as its highest `?N`). Binding beyond that is
//! SQLITE_RANGE, a parameter never bound reads NULL, bindings survive
//! `reset`, and a NaN binds as NULL.

use ephyra::gens;
use ephyra::prelude::*;
use sqlite_vdbe::{Connection, Insn, StepResult, Value as V};
use std::collections::HashMap;

fn value(g: &mut Source) -> V {
    match g.index(5) {
        0 => V::Null,
        1 => V::Integer(g.draw(&gens::edges(i64::MIN..=i64::MAX))),
        2 => V::Real(g.draw(&gens::f64_bits())),
        3 => V::Text(g.draw(&gens::string_len(gens::char(), 0..=6))),
        _ => V::Blob(g.draw(&gens::vec(gens::int(0u8..=255)).len(0..=6))),
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Case {
    /// The highest parameter a `Variable` reads.
    max: i32,
    /// The parameters read, in order, into consecutive registers.
    reads: Vec<i32>,
    /// Per execution: the `bind` calls made before stepping (index may be
    /// one past `max`).
    rounds: Vec<Vec<(i32, V)>>,
}

fn case(g: &mut Source) -> Case {
    let max = g.int(1i32..=6);
    let n_reads = g.int(0usize..=5);
    let mut reads: Vec<i32> = (0..n_reads).map(|_| g.int(1..=max)).collect();
    reads.insert(g.index(reads.len() + 1), max);
    let n_rounds = g.int(1usize..=3);
    let rounds = (0..n_rounds)
        .map(|_| {
            let n = g.int(0usize..=4);
            (0..n).map(|_| (g.int(1..=max + 1), value(g))).collect()
        })
        .collect();
    Case { max, reads, rounds }
}

fn cases() -> BoxGen<Case> {
    case.boxed()
}

fn same(a: &V, b: &V) -> bool {
    match (a, b) {
        (V::Real(x), V::Real(y)) => x.to_bits() == y.to_bits(),
        _ => a == b,
    }
}

#[ephyra::test(gen = cases(), tests = 3000)]
fn variables_read_bound_values(c: Case) {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let n = c.reads.len() as i32;
    let start = b.alloc_registers(n);
    for (i, &param) in c.reads.iter().enumerate() {
        b.add(Insn::Variable {
            param,
            dest: start + i as i32,
        });
    }
    b.add(Insn::ResultRow { start, count: n });
    b.add(Insn::Halt);
    let mut p = b.finish(n as u16).unwrap();

    let mut bound: HashMap<i32, V> = HashMap::new();
    for (round, binds) in c.rounds.iter().enumerate() {
        for (idx, v) in binds {
            let got = p.bind(*idx, v);
            assert_eq!(
                got.is_ok(),
                *idx <= c.max,
                "round {round}: bind({idx}) with {} parameters returned {got:?}",
                c.max
            );
            if got.is_ok() {
                let v = match v {
                    V::Real(r) if r.is_nan() => V::Null,
                    v => v.clone(),
                };
                bound.insert(*idx, v);
            }
        }
        assert_eq!(p.step().unwrap(), StepResult::Row);
        for (i, param) in c.reads.iter().enumerate() {
            let got = p.column_value(i as i32);
            let expected = bound.get(param).cloned().unwrap_or(V::Null);
            assert!(
                same(&got, &expected),
                "round {round}: Variable {param} read {got:?}, bound {expected:?}"
            );
        }
        p.reset();
    }
}
