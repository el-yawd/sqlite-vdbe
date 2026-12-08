//! Property test (ephyra): `SeekScan` before `SeekGE` + `IdxGT` (SQLite's
//! pattern for `x IN (...)` on an index) finds exactly the keys in the index,
//! for any step budget, when the keys looked up ascend.

use ephyra::gens;
use ephyra::prelude::*;
use sqlite_vdbe::{Connection, Insn, KeyInfo, StepResult, Value as V};

#[derive(Clone, Debug, PartialEq)]
struct Case {
    entries: Vec<i64>,
    /// Where the cursor starts: `SeekGE` to this key (at most the first probe).
    start: i64,
    /// Ascending keys to look up, each with a step budget.
    probes: Vec<(i64, i32)>,
}

fn case(g: &mut Source) -> Case {
    let mut entries: Vec<i64> = (0..g.int(0usize..=12))
        .map(|_| g.draw(&gens::int(0i64..=20)))
        .collect();
    entries.sort();
    entries.dedup();
    let mut probes: Vec<(i64, i32)> = (0..g.int(1usize..=8))
        .map(|_| (g.draw(&gens::int(0i64..=21)), g.int(0i32..=4)))
        .collect();
    probes.sort_by_key(|p| p.0);
    let start = g.draw(&gens::int(-1i64..=probes[0].0));
    Case {
        entries,
        start,
        probes,
    }
}

fn cases() -> BoxGen<Case> {
    case.boxed()
}

#[ephyra::test(gen = cases(), tests = 3000)]
fn seek_scan_finds_the_keys_in_the_index(c: Case) {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let cursor = b.alloc_cursor();
    let (key, rec, out) = (b.alloc_register(), b.alloc_register(), b.alloc_register());
    b.add(Insn::OpenEphemeralIndex {
        cursor,
        key_info: KeyInfo::new(1),
    });
    for e in &c.entries {
        b.add(Insn::Int64 {
            value: *e,
            dest: key,
        });
        b.add(Insn::MakeRecord {
            start: key,
            count: 1,
            dest: rec,
            affinities: vec![],
        });
        b.add(Insn::IdxInsert { cursor, key: rec });
    }
    // Position the cursor.
    let positioned = b.make_label();
    b.add(Insn::Int64 {
        value: c.start,
        dest: key,
    });
    b.add(Insn::SeekGE {
        cursor,
        target: positioned,
        key,
        num_fields: 1,
    });
    b.resolve_label(positioned);
    for (k, steps) in &c.probes {
        let (found, miss, done) = (b.make_label(), b.make_label(), b.make_label());
        b.add(Insn::Int64 {
            value: *k,
            dest: key,
        });
        b.add(Insn::SeekScan {
            steps: *steps,
            target: found,
        });
        b.add(Insn::SeekGE {
            cursor,
            target: miss,
            key,
            num_fields: 1,
        });
        b.add(Insn::IdxGT {
            cursor,
            target: miss,
            key,
            num_fields: 1,
        });
        b.resolve_label(found);
        b.add(Insn::Column {
            cursor,
            column: 0,
            dest: out,
        });
        b.add(Insn::Goto { target: done });
        b.resolve_label(miss);
        b.add(Insn::Null {
            dest: out,
            count: 0,
        });
        b.resolve_label(done);
        b.add(Insn::ResultRow {
            start: out,
            count: 1,
        });
    }
    b.add(Insn::Halt);
    let mut p = b.finish(1).unwrap();
    for (k, steps) in &c.probes {
        assert_eq!(p.step().unwrap(), StepResult::Row);
        let expected = if c.entries.contains(k) {
            V::Integer(*k)
        } else {
            V::Null
        };
        assert_eq!(
            p.column_value(0),
            expected,
            "key {k} with {steps} steps in {c:?}"
        );
    }
    assert_eq!(p.step().unwrap(), StepResult::Done);
}
