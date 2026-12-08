//! Property test (ephyra): a table's index, opened with `OpenReadIndex` or
//! `ReopenIdx` and a `KeyInfo` that describes it, scans in exactly the order
//! SQL's `ORDER BY` gives for the index's columns (collations, ASC/DESC),
//! then the rowid. Optionally one entry is first deleted with
//! `OpenWriteIndex` + `IdxDelete`.

mod common;

use common::{Coll, load_key, pool, same_rows};
use ephyra::prelude::*;
use sqlite_vdbe::{Connection, Insn, KeyInfo, StepResult, Value as V};

#[derive(Clone, Debug, PartialEq)]
struct Case {
    fields: Vec<(Coll, bool)>,
    rows: Vec<Vec<V>>,
    reopen: bool,
    /// Delete this row's index entry first.
    delete: Option<usize>,
}

fn case(g: &mut Source) -> Case {
    let pool = pool();
    let m = g.int(1usize..=3);
    let fields = (0..m)
        .map(|_| (g.draw(&ephyra::any::<Coll>()), g.bool()))
        .collect();
    let rows: Vec<Vec<V>> = (0..g.int(0usize..=10))
        .map(|_| (0..m).map(|_| pool[g.index(pool.len())].clone()).collect())
        .collect();
    let delete = if !rows.is_empty() && g.bool() {
        Some(g.index(rows.len()))
    } else {
        None
    };
    Case {
        fields,
        rows,
        reopen: g.bool(),
        delete,
    }
}

fn cases() -> BoxGen<Case> {
    case.boxed()
}

fn exec(conn: &Connection, sql: &str, params: &[V]) {
    let mut s = conn.prepare(sql).unwrap();
    for (i, v) in params.iter().enumerate() {
        s.bind(i as i32 + 1, v).unwrap();
    }
    assert_eq!(s.step().unwrap(), StepResult::Done);
}

fn query(conn: &Connection, sql: &str, width: usize) -> Vec<Vec<V>> {
    let mut s = conn.prepare(sql).unwrap();
    let mut out = Vec::new();
    while s.step().unwrap() == StepResult::Row {
        out.push((0..width as i32).map(|i| s.column_value(i)).collect());
    }
    out
}

#[ephyra::test(gen = cases(), tests = 1000)]
fn index_scans_in_sql_order(c: Case) {
    let m = c.fields.len();
    let mut conn = Connection::open_in_memory().unwrap();
    let cols: Vec<String> = (0..m).map(|i| format!("c{i}")).collect();
    exec(&conn, &format!("CREATE TABLE t({})", cols.join(", ")), &[]);
    let terms: Vec<String> = c
        .fields
        .iter()
        .enumerate()
        .map(|(i, (coll, desc))| {
            format!(
                "c{i} COLLATE {}{}",
                coll.collation().name(),
                if *desc { " DESC" } else { "" }
            )
        })
        .collect();
    exec(
        &conn,
        &format!("CREATE INDEX i ON t({})", terms.join(", ")),
        &[],
    );
    let marks: Vec<String> = (1..=m).map(|i| format!("?{i}")).collect();
    for r in &c.rows {
        exec(
            &conn,
            &format!("INSERT INTO t VALUES({})", marks.join(", ")),
            r,
        );
    }
    let root = query(
        &conn,
        "SELECT rootpage FROM sqlite_schema WHERE name = 'i'",
        1,
    )[0][0]
        .clone();
    let V::Integer(root) = root else { panic!() };
    let mut expected = query(
        &conn,
        &format!(
            "SELECT {}, rowid FROM t ORDER BY {}, rowid",
            cols.join(", "),
            terms.join(", ")
        ),
        m + 1,
    );

    let mut key_info = KeyInfo::new(m).with_extra(1);
    for (i, (coll, desc)) in c.fields.iter().enumerate() {
        key_info = key_info.collation(i, coll.collation());
        if *desc {
            key_info = key_info.desc(i);
        }
    }
    let n = m as i32;

    if let Some(d) = c.delete {
        let entry = expected.remove(
            expected
                .iter()
                .position(|e| e[m] == V::Integer(d as i64 + 1))
                .unwrap(),
        );
        let mut b = conn.new_program().unwrap();
        let cursor = b.alloc_cursor();
        let key = b.alloc_registers(n + 1);
        b.add(Insn::Transaction {
            db_num: 0,
            write: 1,
        });
        b.add(Insn::OpenWriteIndex {
            cursor,
            root_page: root as i32,
            db_num: 0,
            key_info: key_info.clone(),
        });
        load_key(&mut b, &entry, key);
        b.add(Insn::IdxDelete {
            cursor,
            key,
            num_fields: n + 1,
        });
        b.add(Insn::Halt);
        let mut p = b.finish(0).unwrap();
        assert_eq!(p.step().unwrap(), StepResult::Done);
    }

    let mut b = conn.new_program().unwrap();
    let cursor = b.alloc_cursor();
    let out = b.alloc_registers(n + 1);
    b.add(Insn::Transaction {
        db_num: 0,
        write: 0,
    });
    b.add(if c.reopen {
        Insn::ReopenIdx {
            cursor,
            root_page: root as i32,
            db_num: 0,
            key_info,
        }
    } else {
        Insn::OpenReadIndex {
            cursor,
            root_page: root as i32,
            db_num: 0,
            key_info,
        }
    });
    let (top, end) = (b.make_label(), b.make_label());
    b.add(Insn::Rewind {
        cursor,
        target: end,
    });
    b.resolve_label(top);
    for i in 0..n {
        b.add(Insn::Column {
            cursor,
            column: i,
            dest: out + i,
        });
    }
    b.add(Insn::IdxRowid {
        cursor,
        dest: out + n,
    });
    b.add(Insn::ResultRow {
        start: out,
        count: n + 1,
    });
    b.add(Insn::Next {
        cursor,
        target: top,
    });
    b.resolve_label(end);
    b.add(Insn::Halt);
    let mut p = b.finish((n + 1) as u16).unwrap();
    let mut got = Vec::new();
    while p.step().unwrap() == StepResult::Row {
        got.push((0..n + 1).map(|i| p.column_value(i)).collect::<Vec<_>>());
    }
    assert!(
        same_rows(&got, &expected),
        "scan of {terms:?}\n  program: {got:?}\n  SQL:     {expected:?}"
    );
}
