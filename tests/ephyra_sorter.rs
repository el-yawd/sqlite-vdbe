//! Property tests (ephyra): the sorter and `Compare` order values by their
//! `KeyInfo`, as SQL compares them (see `common::Comparator`).
//!
//! - `sorter_sorts_by_key_info`: records inserted with `SorterInsert` come
//!   out of `SorterSort`/`SorterData`/`SorterNext` (read through an
//!   `OpenPseudo` cursor) as a permutation of the input, in non-decreasing
//!   key order. `SorterCompare` against a fixed probe jumps exactly when the
//!   first `k` fields differ or the sorter record has a NULL in them.
//! - `compare_jump_matches_model`: `Compare` + `Jump` take the branch for
//!   the sign of the comparison.

mod common;

use std::cmp::Ordering;

use common::{Coll, Comparator, load_key, pool};
use ephyra::prelude::*;
use sqlite_vdbe::{Connection, Insn, KeyInfo, StepResult, Value as V};

type Fields = Vec<(Coll, bool)>;

fn fields(g: &mut Source) -> Fields {
    let n = g.int(1usize..=3);
    (0..n)
        .map(|_| (g.draw(&ephyra::any::<Coll>()), g.bool()))
        .collect()
}

fn key(g: &mut Source, n: usize) -> Vec<V> {
    let pool = pool();
    (0..n).map(|_| pool[g.index(pool.len())].clone()).collect()
}

fn key_info(fields: &Fields) -> KeyInfo {
    let mut k = KeyInfo::new(fields.len());
    for (i, (coll, desc)) in fields.iter().enumerate() {
        k = k.collation(i, coll.collation());
        if *desc {
            k = k.desc(i);
        }
    }
    k
}

#[derive(Clone, Debug, PartialEq)]
struct SortCase {
    fields: Fields,
    rows: Vec<Vec<V>>,
    /// `SorterCompare` compares the first `k` fields with `probe`.
    k: usize,
    probe: Vec<V>,
}

fn sort_case(g: &mut Source) -> SortCase {
    let fields = fields(g);
    let n = fields.len();
    let rows = (0..g.int(0usize..=12)).map(|_| key(g, n)).collect();
    let k = g.int(1..=n);
    let probe = key(g, n);
    SortCase {
        fields,
        rows,
        k,
        probe,
    }
}

fn sort_cases() -> BoxGen<SortCase> {
    sort_case.boxed()
}

#[ephyra::test(gen = sort_cases(), tests = 1000)]
fn sorter_sorts_by_key_info(c: SortCase) {
    check_sort(c);
}

fn check_sort(c: SortCase) {
    let n = c.fields.len() as i32;
    // Each record is the key plus the row's index, so rows stay identifiable.
    let width = n + 1;
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    // Cursor 0 is never opened: SorterData must not touch it.
    let _unused = b.alloc_cursor();
    let (sorter, pseudo) = (b.alloc_cursor(), b.alloc_cursor());
    let vals = b.alloc_registers(width);
    let (rec, probe) = (b.alloc_register(), b.alloc_register());
    let out = b.alloc_registers(width + 1);
    b.add(Insn::SorterOpen {
        cursor: sorter,
        key_info: key_info(&c.fields).with_extra(1),
    });
    for (i, r) in c.rows.iter().enumerate() {
        load_key(&mut b, r, vals);
        b.add(Insn::Int64 {
            value: i as i64,
            dest: vals + n,
        });
        b.add(Insn::MakeRecord {
            start: vals,
            count: width,
            dest: rec,
            affinities: vec![],
        });
        b.add(Insn::SorterInsert {
            cursor: sorter,
            key: rec,
        });
    }
    load_key(&mut b, &c.probe, vals);
    b.add(Insn::Int64 {
        value: -1,
        dest: vals + n,
    });
    b.add(Insn::MakeRecord {
        start: vals,
        count: width,
        dest: probe,
        affinities: vec![],
    });
    b.add(Insn::OpenPseudo {
        cursor: pseudo,
        content: rec,
        num_columns: width,
    });
    let (top, differ, next, end) = (
        b.make_label(),
        b.make_label(),
        b.make_label(),
        b.make_label(),
    );
    b.add(Insn::SorterSort {
        cursor: sorter,
        target: end,
    });
    b.resolve_label(top);
    b.add(Insn::SorterData {
        cursor: sorter,
        dest: rec,
        pseudo_cursor: Some(pseudo),
    });
    for i in 0..width {
        b.add(Insn::Column {
            cursor: pseudo,
            column: i,
            dest: out + i,
        });
    }
    b.add(Insn::SorterCompare {
        cursor: sorter,
        target: differ,
        key: probe,
        num_fields: c.k as i32,
    });
    b.add(Insn::Integer {
        value: 0,
        dest: out + width,
    });
    b.add(Insn::Goto { target: next });
    b.resolve_label(differ);
    b.add(Insn::Integer {
        value: 1,
        dest: out + width,
    });
    b.resolve_label(next);
    b.add(Insn::ResultRow {
        start: out,
        count: width + 1,
    });
    b.add(Insn::SorterNext {
        cursor: sorter,
        target: top,
    });
    b.resolve_label(end);
    b.add(Insn::Halt);
    let mut p = b.finish((width + 1) as u16).unwrap();
    let mut got: Vec<Vec<V>> = Vec::new();
    while p.step().unwrap() == StepResult::Row {
        got.push((0..width + 1).map(|i| p.column_value(i)).collect());
    }

    let cmp = Comparator::new();
    let n = n as usize;
    // A permutation of the input, values unchanged.
    let mut by_index: Vec<Option<Vec<V>>> = vec![None; c.rows.len()];
    for r in &got {
        let V::Integer(i) = r[n] else {
            panic!("bad row {r:?}")
        };
        assert!(by_index[i as usize].is_none(), "row {i} came out twice");
        by_index[i as usize] = Some(r[..n].to_vec());
    }
    for (i, r) in c.rows.iter().enumerate() {
        let back = by_index[i].as_ref().expect("a row is missing");
        assert!(
            common::same_rows(std::slice::from_ref(back), std::slice::from_ref(r)),
            "row {i} changed: {r:?} -> {back:?}"
        );
    }
    // In key order.
    for w in got.windows(2) {
        assert_ne!(
            cmp.key(&c.fields, &w[0][..n], &w[1][..n]),
            Ordering::Greater,
            "out of order: {:?} before {:?}",
            &w[0][..n],
            &w[1][..n]
        );
    }
    // SorterCompare.
    for r in &got {
        let entry = &r[..c.k];
        let expected = entry.contains(&V::Null)
            || cmp.key(&c.fields, entry, &c.probe[..c.k]) != Ordering::Equal;
        assert_eq!(
            r[n + 1],
            V::Integer(expected as i64),
            "SorterCompare of {entry:?} with probe {:?}",
            &c.probe[..c.k]
        );
    }
}

#[derive(Clone, Debug, PartialEq)]
struct CmpCase {
    fields: Fields,
    lhs: Vec<V>,
    rhs: Vec<V>,
}

fn cmp_case(g: &mut Source) -> CmpCase {
    let fields = fields(g);
    let n = fields.len();
    CmpCase {
        lhs: key(g, n),
        rhs: key(g, n),
        fields,
    }
}

fn cmp_cases() -> BoxGen<CmpCase> {
    cmp_case.boxed()
}

#[ephyra::test(gen = cmp_cases(), tests = 3000)]
fn compare_jump_matches_model(c: CmpCase) {
    let n = c.fields.len() as i32;
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let (lhs, rhs, out) = (
        b.alloc_registers(n),
        b.alloc_registers(n),
        b.alloc_register(),
    );
    load_key(&mut b, &c.lhs, lhs);
    load_key(&mut b, &c.rhs, rhs);
    let (lt, eq, gt, done) = (
        b.make_label(),
        b.make_label(),
        b.make_label(),
        b.make_label(),
    );
    b.add(Insn::Compare {
        lhs,
        rhs,
        key_info: key_info(&c.fields),
    });
    b.add(Insn::Jump {
        neg: lt,
        zero: eq,
        pos: gt,
    });
    for (label, v) in [(lt, -1), (eq, 0), (gt, 1)] {
        b.resolve_label(label);
        b.add(Insn::Integer {
            value: v,
            dest: out,
        });
        b.add(Insn::Goto { target: done });
    }
    b.resolve_label(done);
    b.add(Insn::ResultRow {
        start: out,
        count: 1,
    });
    b.add(Insn::Halt);
    let mut p = b.finish(1).unwrap();
    assert_eq!(p.step().unwrap(), StepResult::Row);
    let expected = match Comparator::new().key(&c.fields, &c.lhs, &c.rhs) {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    };
    assert_eq!(p.column_int(0), expected, "{c:?}");
}
