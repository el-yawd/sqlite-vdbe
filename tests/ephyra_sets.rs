//! Property tests (ephyra) for the set opcodes, against models.
//!
//! - `bloom_filter_matches_model`: `FilterAdd`/`Filter` over integer keys of
//!   1..=3 registers. SQLite hashes integer keys as the wrapping sum of the
//!   key registers and uses bit `hash % (8 * filter bytes)`, so the model
//!   predicts every jump exactly. In particular, a key that was added never
//!   jumps (no false negatives).
//! - `rowset_matches_model`: `RowSetTest` used as SQLite documents it: values
//!   are inserted in phases, the first phase has P4 = 0 and later ones
//!   increasing positive ids, and values within a phase are distinct. A test
//!   jumps exactly when the value was inserted in an earlier phase.

use ephyra::prelude::*;
use sqlite_vdbe::{Connection, Insn, StepResult};

fn small_int(g: &mut Source) -> i64 {
    match g.int(0u8..=4) {
        0 => *g.pick(&[0, 1, -1, i64::MAX, i64::MIN]),
        _ => g.int(-40i64..=40),
    }
}

// ---------------------------------------------------------------------------
// Bloom filter
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
enum FilterOp {
    Add(Vec<i64>),
    Test(Vec<i64>),
}

#[derive(Clone, Debug, PartialEq)]
struct FilterCase {
    bytes: i32,
    width: usize,
    ops: Vec<FilterOp>,
}

fn filter_case(g: &mut Source) -> FilterCase {
    let bytes = *g.pick(&[1, 2, 8, 64, 512]);
    let width = g.int(1usize..=3);
    let n = g.int(0usize..=30);
    let mut ops = Vec::new();
    let mut added: Vec<Vec<i64>> = Vec::new();
    for _ in 0..n {
        let key: Vec<i64> = if !added.is_empty() && g.bool_with(0.3) {
            added[g.index(added.len())].clone()
        } else {
            (0..width).map(|_| small_int(g)).collect()
        };
        if g.bool() {
            added.push(key.clone());
            ops.push(FilterOp::Add(key));
        } else {
            ops.push(FilterOp::Test(key));
        }
    }
    FilterCase { bytes, width, ops }
}

#[ephyra::shrinker]
fn shrink_filter_case(c: &FilterCase) -> Vec<FilterCase> {
    let mut out = Vec::new();
    for i in 0..c.ops.len() {
        let mut d = c.clone();
        d.ops.remove(i);
        out.push(d);
    }
    out
}

fn filter_cases() -> BoxGen<FilterCase> {
    filter_case.with_shrink(shrink_filter_case).boxed()
}

fn bit(key: &[i64], bytes: i32) -> u64 {
    let h = key.iter().fold(0u64, |h, k| h.wrapping_add(*k as u64));
    h % (bytes as u64 * 8)
}

#[ephyra::test(gen = filter_cases(), tests = 3000)]
fn bloom_filter_matches_model(c: FilterCase) {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let filter = b.alloc_register();
    let key = b.alloc_registers(c.width as i32);
    let out = b.alloc_register();
    // A zero-filled blob of `bytes` bytes is an empty filter.
    b.add(Insn::Blob {
        value: vec![0; c.bytes as usize],
        dest: filter,
    });
    let mut expected = Vec::new();
    let mut bits = std::collections::HashSet::new();
    for op in &c.ops {
        let k = match op {
            FilterOp::Add(k) | FilterOp::Test(k) => k,
        };
        for (i, v) in k.iter().enumerate() {
            b.add(Insn::Int64 {
                value: *v,
                dest: key + i as i32,
            });
        }
        match op {
            FilterOp::Add(_) => {
                bits.insert(bit(k, c.bytes));
                b.add(Insn::FilterAdd {
                    filter,
                    key_start: key,
                    key_count: c.width as i32,
                });
            }
            FilterOp::Test(_) => {
                // out = 1 if Filter jumps (key definitely absent), else 0.
                let absent = b.make_label();
                let done = b.make_label();
                b.add(Insn::Filter {
                    filter,
                    target: absent,
                    key_start: key,
                    key_count: c.width as i32,
                });
                b.add(Insn::Integer {
                    value: 0,
                    dest: out,
                });
                b.add(Insn::Goto { target: done });
                b.resolve_label(absent);
                b.add(Insn::Integer {
                    value: 1,
                    dest: out,
                });
                b.resolve_label(done);
                b.add(Insn::ResultRow {
                    start: out,
                    count: 1,
                });
                expected.push(!bits.contains(&bit(k, c.bytes)));
            }
        }
    }
    b.add(Insn::Halt);
    let mut p = b.finish(1).unwrap();
    let mut jumped = Vec::new();
    while p.step().unwrap() == StepResult::Row {
        jumped.push(p.column_int(0) == 1);
    }
    assert_eq!(jumped, expected, "Filter jumps (true = key absent)");
}

// ---------------------------------------------------------------------------
// RowSet
// ---------------------------------------------------------------------------

/// Phases of distinct values; phase 0 is inserted with P4 = 0 (insert only),
/// phase i > 0 with P4 = i (test, then insert).
#[derive(Clone, Debug, PartialEq)]
struct RowSetCase {
    phases: Vec<Vec<i64>>,
}

fn rowset_case(g: &mut Source) -> RowSetCase {
    let n = g.int(1usize..=5);
    let phases = (0..n)
        .map(|_| {
            let len = g.int(0usize..=8);
            let mut vals: Vec<i64> = Vec::new();
            while vals.len() < len {
                let v = g.int(-6i64..=6);
                if !vals.contains(&v) {
                    vals.push(v);
                }
            }
            vals
        })
        .collect();
    RowSetCase { phases }
}

#[ephyra::shrinker]
fn shrink_rowset_case(c: &RowSetCase) -> Vec<RowSetCase> {
    let mut out = Vec::new();
    for p in 1..c.phases.len() {
        let mut d = c.clone();
        d.phases.remove(p);
        out.push(d);
    }
    for p in 0..c.phases.len() {
        for i in 0..c.phases[p].len() {
            let mut d = c.clone();
            d.phases[p].remove(i);
            out.push(d);
        }
    }
    out
}

fn rowset_cases() -> BoxGen<RowSetCase> {
    rowset_case.with_shrink(shrink_rowset_case).boxed()
}

#[ephyra::test(gen = rowset_cases(), tests = 3000)]
fn rowset_matches_model(c: RowSetCase) {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let set = b.alloc_register();
    let val = b.alloc_register();
    let out = b.alloc_register();
    let mut expected = Vec::new();
    let mut earlier: Vec<i64> = Vec::new();
    for (phase, vals) in c.phases.iter().enumerate() {
        for v in vals {
            b.add(Insn::Int64 {
                value: *v,
                dest: val,
            });
            let found = b.make_label();
            let done = b.make_label();
            b.add(Insn::RowSetTest {
                rowset: set,
                target: found,
                value: val,
                set_num: phase as i32,
            });
            b.add(Insn::Integer {
                value: 0,
                dest: out,
            });
            b.add(Insn::Goto { target: done });
            b.resolve_label(found);
            b.add(Insn::Integer {
                value: 1,
                dest: out,
            });
            b.resolve_label(done);
            b.add(Insn::ResultRow {
                start: out,
                count: 1,
            });
            // Phase 0 only inserts; later phases find values from earlier ones.
            expected.push(phase > 0 && earlier.contains(v));
        }
        earlier.extend(vals);
    }
    b.add(Insn::Halt);
    let mut p = b.finish(1).unwrap();
    let mut found = Vec::new();
    while p.step().unwrap() == StepResult::Row {
        found.push(p.column_int(0) == 1);
    }
    assert_eq!(found, expected, "RowSetTest jumps (true = found)");
}
