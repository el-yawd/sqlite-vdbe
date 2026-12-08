//! Property test (ephyra): `Copy` and `Move` over a register file match a
//! model that copies one register at a time, from the first: `Copy` leaves
//! the sources, `Move` sets them to NULL.

use ephyra::gens;
use ephyra::prelude::*;
use sqlite_vdbe::{Connection, Insn, StepResult, Value as V};

#[derive(Clone, Debug, PartialEq)]
enum Op {
    Copy {
        src: usize,
        dest: usize,
        count: usize,
    },
    Move {
        src: usize,
        dest: usize,
        count: usize,
    },
}

#[derive(Clone, Debug, PartialEq)]
struct Case {
    values: Vec<V>,
    ops: Vec<Op>,
}

fn value(g: &mut Source) -> V {
    match g.index(3) {
        0 => V::Null,
        1 => V::Integer(g.draw(&gens::int(-9i64..=9))),
        _ => V::Text(["a", "bc", "", "long text, heap allocated"][g.index(4)].to_string()),
    }
}

fn case(g: &mut Source) -> Case {
    let n = g.int(2usize..=10);
    let values = (0..n).map(|_| value(g)).collect();
    let mut ops = Vec::new();
    for _ in 0..g.int(1usize..=6) {
        let count = g.int(1..=n / 2);
        let src = g.int(0..=n - count);
        if g.bool() {
            // Any other start (overlap allowed), but not onto itself.
            let dest = g.int(0..=n - count);
            if dest != src {
                ops.push(Op::Copy { src, dest, count });
            }
        } else {
            // A destination that does not overlap the source.
            let free: Vec<usize> = (0..=n - count)
                .filter(|&d| d + count <= src || src + count <= d)
                .collect();
            if !free.is_empty() {
                let dest = free[g.index(free.len())];
                ops.push(Op::Move { src, dest, count });
            }
        }
    }
    Case { values, ops }
}

fn cases() -> BoxGen<Case> {
    case.boxed()
}

#[ephyra::test(gen = cases(), tests = 3000)]
fn copy_and_move_match_model(c: Case) {
    let n = c.values.len();
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let first = b.alloc_registers(n as i32);
    for (i, v) in c.values.iter().enumerate() {
        let dest = first + i as i32;
        b.add(match v {
            V::Null => Insn::Null { dest, count: 1 },
            V::Integer(x) => Insn::Int64 { value: *x, dest },
            V::Text(t) => Insn::String8 {
                value: t.clone(),
                dest,
            },
            _ => unreachable!(),
        });
    }
    let mut model = c.values.clone();
    for op in &c.ops {
        match *op {
            Op::Copy { src, dest, count } => {
                b.add(Insn::Copy {
                    src: first + src as i32,
                    dest: first + dest as i32,
                    count: count as i32,
                });
                for i in 0..count {
                    model[dest + i] = model[src + i].clone();
                }
            }
            Op::Move { src, dest, count } => {
                b.add(Insn::Move {
                    src: first + src as i32,
                    dest: first + dest as i32,
                    count: count as i32,
                });
                for i in 0..count {
                    model[dest + i] = std::mem::take(&mut model[src + i]);
                }
            }
        }
    }
    b.add(Insn::ResultRow {
        start: first,
        count: n as i32,
    });
    b.add(Insn::Halt);
    let mut p = b.finish(n as u16).unwrap();
    assert_eq!(p.step().unwrap(), StepResult::Row);
    let got: Vec<V> = (0..n as i32).map(|i| p.column_value(i)).collect();
    assert_eq!(got, model, "{c:?}");
}
