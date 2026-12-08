//! Property test (ephyra): an ephemeral index (`OpenEphemeralIndex`, ordered
//! by a `KeyInfo`) behaves like a sorted list of keys under SQLite's own
//! value comparison.
//!
//! A random `KeyInfo` (1-3 fields, each with a collation and ASC/DESC) and a
//! random sequence of operations: insert a key (`MakeRecord` + `IdxInsert`),
//! seek with a key prefix (`SeekGE/GT/LE/LT`), test a prefix (`Found`,
//! `NotFound`, `NoConflict`), compare the entry under the cursor (`IdxGE/GT/
//! LE/LT`), delete a key (`IdxDelete`), or scan (`Rewind`/`Next`).
//!
//! The model is a sorted `Vec` of keys. Two values compare as SQL compares
//! them, `?1 = ?2 COLLATE <c>` and `?1 < ?2 COLLATE <c>`, with NULL equal to
//! NULL and smaller than anything else (as in an index); DESC fields flip.
//! Values are drawn from a small pool so that keys collide (`'a'`, `'A'`,
//! `'a '`; `1`, `1.0`).

mod common;

use std::cmp::Ordering;

use common::{Coll, Comparator, load_key, pool, same_rows};
use ephyra::Arbitrary;
use ephyra::prelude::*;
use sqlite_vdbe::{
    Connection, Insn, KeyInfo, Program, ProgramBuilder, Reg, StepResult, Value as V,
};

// ---------------------------------------------------------------------------
// Generators
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Arbitrary)]
enum Dir {
    GE,
    GT,
    LE,
    LT,
}

#[derive(Clone, Copy, Debug, PartialEq, Arbitrary)]
enum Probe {
    Found,
    NotFound,
    NoConflict,
}

#[derive(Clone, Debug, PartialEq)]
enum Op {
    Insert(Vec<V>),
    Seek(Dir, Vec<V>),
    Probe(Probe, Vec<V>),
    /// `SeekGE` to the first key, then `Idx<dir>` against the second.
    SeekThenIdx(Vec<V>, Dir, Vec<V>),
    Delete(Vec<V>),
    Scan,
}

#[derive(Clone, Debug, PartialEq)]
struct Case {
    fields: Vec<(Coll, bool)>,
    ops: Vec<Op>,
}

fn case(g: &mut Source) -> Case {
    let pool = pool();
    let n = g.int(1usize..=3);
    let fields = (0..n)
        .map(|_| (g.draw(&ephyra::any::<Coll>()), g.bool()))
        .collect();
    let key = |g: &mut Source, len: usize| -> Vec<V> {
        (0..len)
            .map(|_| pool[g.index(pool.len())].clone())
            .collect()
    };
    let n_ops = g.int(1usize..=24);
    let mut ops = Vec::new();
    for _ in 0..n_ops {
        let op = match g.index(10) {
            0..=3 => Op::Insert(key(g, n)),
            4 | 5 => {
                let len = g.int(1..=n);
                Op::Seek(g.draw(&ephyra::any::<Dir>()), key(g, len))
            }
            6 => {
                let len = g.int(1..=n);
                Op::Probe(g.draw(&ephyra::any::<Probe>()), key(g, len))
            }
            7 => {
                let (a, b) = (g.int(1..=n), g.int(1..=n));
                Op::SeekThenIdx(key(g, a), g.draw(&ephyra::any::<Dir>()), key(g, b))
            }
            8 => Op::Delete(key(g, n)),
            _ => Op::Scan,
        };
        ops.push(op);
    }
    Case { fields, ops }
}

fn cases() -> BoxGen<Case> {
    case.boxed()
}

// ---------------------------------------------------------------------------
// The model
// ---------------------------------------------------------------------------

/// One output row: the op's index, a tag, and a key (or NULLs).
type Row = Vec<V>;

const TAG_MISS: i64 = 0;
const TAG_HIT: i64 = 1;
const TAG_SCAN: i64 = 2;

fn row(i: usize, tag: i64, key: Option<&[V]>, n: usize) -> Row {
    let mut r = vec![V::Integer(i as i64), V::Integer(tag)];
    match key {
        Some(k) => r.extend(k.iter().cloned()),
        None => r.extend(std::iter::repeat_n(V::Null, n)),
    }
    r
}

/// The rows the model expects, and whether the program ends in an error
/// (`IdxDelete` of a missing key is SQLITE_CORRUPT_INDEX).
fn model(c: &Case, cmp: &Comparator) -> (Vec<Row>, bool) {
    let n = c.fields.len();
    let f = &c.fields;
    let mut index: Vec<Vec<V>> = Vec::new();
    let mut rows = Vec::new();
    let seek = |index: &Vec<Vec<V>>, dir: Dir, p: &[V]| -> Option<usize> {
        let ords: Vec<Ordering> = index.iter().map(|e| cmp.key(f, e, p)).collect();
        match dir {
            Dir::GE => ords.iter().position(|o| o.is_ge()),
            Dir::GT => ords.iter().position(|o| o.is_gt()),
            Dir::LE => ords.iter().rposition(|o| o.is_le()),
            Dir::LT => ords.iter().rposition(|o| o.is_lt()),
        }
    };
    for (i, op) in c.ops.iter().enumerate() {
        match op {
            Op::Insert(k) => match index.iter().position(|e| cmp.key(f, e, k).is_ge()) {
                // An equal key is overwritten.
                Some(at) if cmp.key(f, &index[at], k).is_eq() => index[at] = k.clone(),
                Some(at) => index.insert(at, k.clone()),
                None => index.push(k.clone()),
            },
            Op::Seek(dir, p) => match seek(&index, *dir, p) {
                Some(at) => rows.push(row(i, TAG_HIT, Some(&index[at]), n)),
                None => rows.push(row(i, TAG_MISS, None, n)),
            },
            Op::Probe(kind, p) => {
                let found = index.iter().any(|e| cmp.key(f, e, p).is_eq());
                let jumped = match kind {
                    Probe::Found => found,
                    Probe::NotFound => !found,
                    Probe::NoConflict => !found || p.contains(&V::Null),
                };
                rows.push(row(i, jumped as i64, None, n));
            }
            Op::SeekThenIdx(p, dir, q) => match seek(&index, Dir::GE, p) {
                Some(at) => {
                    let o = cmp.key(f, &index[at], q);
                    let jumped = match dir {
                        Dir::GE => o.is_ge(),
                        Dir::GT => o.is_gt(),
                        Dir::LE => o.is_le(),
                        Dir::LT => o.is_lt(),
                    };
                    rows.push(row(i, TAG_HIT + jumped as i64 * 10, None, n));
                }
                None => rows.push(row(i, TAG_MISS, None, n)),
            },
            Op::Delete(k) => match index.iter().position(|e| cmp.key(f, e, k).is_eq()) {
                Some(at) => {
                    index.remove(at);
                }
                None => return (rows, true),
            },
            Op::Scan => {
                for e in &index {
                    rows.push(row(i, TAG_SCAN, Some(e), n));
                }
            }
        }
    }
    (rows, false)
}

// ---------------------------------------------------------------------------
// The program
// ---------------------------------------------------------------------------

fn build(c: &Case, b: &mut ProgramBuilder) {
    let n = c.fields.len() as i32;
    let mut key_info = KeyInfo::new(c.fields.len());
    for (i, (coll, desc)) in c.fields.iter().enumerate() {
        key_info = key_info.collation(i, coll.collation());
        if *desc {
            key_info = key_info.desc(i);
        }
    }
    let cursor = b.alloc_cursor();
    let out = b.alloc_registers(2 + n);
    let key = b.alloc_registers(n);
    let key2 = b.alloc_registers(n);
    let rec = b.alloc_register();
    let (idx, tag, cols) = (out, out + 1, out + 2);
    let emit_row = |b: &mut ProgramBuilder| {
        b.add(Insn::ResultRow {
            start: out,
            count: 2 + n,
        });
    };
    let set = |b: &mut ProgramBuilder, reg: Reg, v: i64| {
        b.add(Insn::Int64 {
            value: v,
            dest: reg,
        });
    };
    let nulls = |b: &mut ProgramBuilder| {
        b.add(Insn::Null {
            dest: cols,
            count: (cols + (n - 1)).index(),
        });
    };
    let read_entry = |b: &mut ProgramBuilder| {
        for j in 0..n {
            b.add(Insn::Column {
                cursor,
                column: j,
                dest: cols + j,
            });
        }
    };

    b.add(Insn::OpenEphemeralIndex { cursor, key_info });
    for (i, op) in c.ops.iter().enumerate() {
        set(b, idx, i as i64);
        match op {
            Op::Insert(k) => {
                load_key(b, k, key);
                b.add(Insn::MakeRecord {
                    start: key,
                    count: n,
                    dest: rec,
                    affinities: vec![],
                });
                b.add(Insn::IdxInsert { cursor, key: rec });
            }
            Op::Seek(dir, p) => {
                load_key(b, p, key);
                let (miss, done) = (b.make_label(), b.make_label());
                let (target, num_fields) = (miss, p.len() as i32);
                b.add(match dir {
                    Dir::GE => Insn::SeekGE {
                        cursor,
                        target,
                        key,
                        num_fields,
                    },
                    Dir::GT => Insn::SeekGT {
                        cursor,
                        target,
                        key,
                        num_fields,
                    },
                    Dir::LE => Insn::SeekLE {
                        cursor,
                        target,
                        key,
                        num_fields,
                    },
                    Dir::LT => Insn::SeekLT {
                        cursor,
                        target,
                        key,
                        num_fields,
                    },
                });
                set(b, tag, TAG_HIT);
                read_entry(b);
                b.add(Insn::Goto { target: done });
                b.resolve_label(miss);
                set(b, tag, TAG_MISS);
                nulls(b);
                b.resolve_label(done);
                emit_row(b);
            }
            Op::Probe(kind, p) => {
                load_key(b, p, key);
                let (jumped, done) = (b.make_label(), b.make_label());
                let (target, num_fields) = (jumped, p.len() as i32);
                b.add(match kind {
                    Probe::Found => Insn::Found {
                        cursor,
                        target,
                        key,
                        num_fields,
                    },
                    Probe::NotFound => Insn::NotFound {
                        cursor,
                        target,
                        key,
                        num_fields,
                    },
                    Probe::NoConflict => Insn::NoConflict {
                        cursor,
                        target,
                        key,
                        num_fields,
                    },
                });
                set(b, tag, 0);
                b.add(Insn::Goto { target: done });
                b.resolve_label(jumped);
                set(b, tag, 1);
                b.resolve_label(done);
                nulls(b);
                emit_row(b);
            }
            Op::SeekThenIdx(p, dir, q) => {
                load_key(b, p, key);
                load_key(b, q, key2);
                let (miss, jumped, done) = (b.make_label(), b.make_label(), b.make_label());
                b.add(Insn::SeekGE {
                    cursor,
                    target: miss,
                    key,
                    num_fields: p.len() as i32,
                });
                let (target, num_fields, key) = (jumped, q.len() as i32, key2);
                b.add(match dir {
                    Dir::GE => Insn::IdxGE {
                        cursor,
                        target,
                        key,
                        num_fields,
                    },
                    Dir::GT => Insn::IdxGT {
                        cursor,
                        target,
                        key,
                        num_fields,
                    },
                    Dir::LE => Insn::IdxLE {
                        cursor,
                        target,
                        key,
                        num_fields,
                    },
                    Dir::LT => Insn::IdxLT {
                        cursor,
                        target,
                        key,
                        num_fields,
                    },
                });
                set(b, tag, TAG_HIT);
                b.add(Insn::Goto { target: done });
                b.resolve_label(jumped);
                set(b, tag, TAG_HIT + 10);
                b.add(Insn::Goto { target: done });
                b.resolve_label(miss);
                set(b, tag, TAG_MISS);
                b.resolve_label(done);
                nulls(b);
                emit_row(b);
            }
            Op::Delete(k) => {
                load_key(b, k, key);
                b.add(Insn::IdxDelete {
                    cursor,
                    key,
                    num_fields: n,
                });
            }
            Op::Scan => {
                let (top, end) = (b.make_label(), b.make_label());
                b.add(Insn::Rewind {
                    cursor,
                    target: end,
                });
                b.resolve_label(top);
                set(b, tag, TAG_SCAN);
                read_entry(b);
                emit_row(b);
                b.add(Insn::Next {
                    cursor,
                    target: top,
                });
                b.resolve_label(end);
            }
        }
    }
    b.add(Insn::Halt);
}

/// Every row, and whether stepping ended in an error (with its code).
fn run(mut p: Program, width: usize) -> (Vec<Row>, Option<Option<i32>>) {
    let mut rows = Vec::new();
    loop {
        match p.step() {
            Ok(StepResult::Row) => {
                rows.push((0..width as i32).map(|i| p.column_value(i)).collect())
            }
            Ok(StepResult::Done) => return (rows, None),
            Err(e) => return (rows, Some(e.sqlite_code())),
        }
    }
}

#[ephyra::test(gen = cases(), tests = 1000)]
fn index_matches_sorted_model(c: Case) {
    let n = c.fields.len();
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    build(&c, &mut b);
    let p = b.finish((2 + n) as u16).unwrap();
    let (got, err) = run(p, 2 + n);
    let (expected, expect_err) = model(&c, &Comparator::new());
    assert!(
        same_rows(&got, &expected),
        "rows differ\n  program: {got:?}\n  model:   {expected:?}"
    );
    match err {
        None => assert!(!expect_err, "expected IdxDelete of a missing key to fail"),
        // SQLITE_CORRUPT, or its extended code SQLITE_CORRUPT_INDEX.
        Some(code) => assert!(
            expect_err && code.map(|c| c & 0xff) == Some(11),
            "unexpected error {code:?}"
        ),
    }
}
