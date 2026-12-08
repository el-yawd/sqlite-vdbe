//! Property tests (ephyra): rows round-trip between SQL and a built program
//! through a real table.
//!
//! - `open_read_reads_sql_rows`: rows inserted with SQL read back unchanged
//!   with `OpenRead` + `Rewind`/`Next` + `Column`.
//! - `open_write_writes_sql_rows`: rows inserted with `OpenWrite` +
//!   `MakeRecord` + `NewRowid` + `Insert` read back unchanged with `Column`
//!   on the same cursor, and with SQL.
//!
//! The table has no column types, so values are stored as they are.

use ephyra::gens;
use ephyra::prelude::*;
use sqlite_vdbe::{Connection, Insn, ProgramBuilder, Reg, StepResult, Value as V};

fn value(g: &mut Source) -> V {
    match g.index(4) {
        0 => V::Null,
        1 => V::Integer(g.draw(&gens::edges(i64::MIN..=i64::MAX))),
        2 => V::Real(g.draw(&gens::f64_range(-1e9..=1e9))),
        _ => V::Text(g.draw(&gens::string_len(gens::char(), 0..=6))),
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Table {
    columns: usize,
    rows: Vec<Vec<V>>,
}

fn table(g: &mut Source) -> Table {
    let columns = g.int(1usize..=12);
    let n = g.int(0usize..=5);
    let rows = (0..n)
        .map(|_| (0..columns).map(|_| value(g)).collect())
        .collect();
    Table { columns, rows }
}

fn tables() -> BoxGen<Table> {
    table.boxed()
}

fn exec(conn: &Connection, sql: &str, params: &[V]) {
    let mut s = conn.prepare(sql).unwrap();
    for (i, v) in params.iter().enumerate() {
        s.bind(i as i32 + 1, v).unwrap();
    }
    assert_eq!(s.step().unwrap(), StepResult::Done);
}

/// Create `t` with `columns` untyped columns and return its root page.
fn create(conn: &Connection, columns: usize) -> i32 {
    let cols: Vec<String> = (0..columns).map(|i| format!("c{i}")).collect();
    exec(conn, &format!("CREATE TABLE t({})", cols.join(", ")), &[]);
    let mut s = conn
        .prepare("SELECT rootpage FROM sqlite_schema WHERE name = 't'")
        .unwrap();
    assert_eq!(s.step().unwrap(), StepResult::Row);
    s.column_int(0)
}

fn select_all(conn: &Connection, columns: usize) -> Vec<Vec<V>> {
    let mut s = conn.prepare("SELECT * FROM t ORDER BY rowid").unwrap();
    let mut rows = Vec::new();
    while s.step().unwrap() == StepResult::Row {
        rows.push((0..columns as i32).map(|i| s.column_value(i)).collect());
    }
    rows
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
        V::Blob(_) => unreachable!(),
    });
}

#[ephyra::test(gen = tables(), tests = 1000)]
fn open_read_reads_sql_rows(t: Table) {
    let mut conn = Connection::open_in_memory().unwrap();
    let root = create(&conn, t.columns);
    let marks: Vec<String> = (1..=t.columns).map(|i| format!("?{i}")).collect();
    for r in &t.rows {
        exec(
            &conn,
            &format!("INSERT INTO t VALUES({})", marks.join(", ")),
            r,
        );
    }

    let n = t.columns as i32;
    let mut b = conn.new_program().unwrap();
    let cursor = b.alloc_cursor();
    let out = b.alloc_registers(n);
    b.add(Insn::Transaction {
        db_num: 0,
        write: 0,
    });
    b.add(Insn::OpenRead {
        cursor,
        root_page: root,
        db_num: 0,
        num_columns: n,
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
    b.add(Insn::ResultRow {
        start: out,
        count: n,
    });
    b.add(Insn::Next {
        cursor,
        target: top,
    });
    b.resolve_label(end);
    b.add(Insn::Halt);
    let mut p = b.finish(n as u16).unwrap();
    let mut got = Vec::new();
    while p.step().unwrap() == StepResult::Row {
        got.push((0..n).map(|i| p.column_value(i)).collect::<Vec<_>>());
    }
    assert_eq!(got, t.rows);
}

#[ephyra::test(gen = tables(), tests = 1000)]
fn open_write_writes_sql_rows(t: Table) {
    let mut conn = Connection::open_in_memory().unwrap();
    let root = create(&conn, t.columns);

    let n = t.columns as i32;
    let mut b = conn.new_program().unwrap();
    let cursor = b.alloc_cursor();
    let vals = b.alloc_registers(n);
    let (rec, rowid) = (b.alloc_register(), b.alloc_register());
    b.add(Insn::Transaction {
        db_num: 0,
        write: 1,
    });
    b.add(Insn::OpenWrite {
        cursor,
        root_page: root,
        db_num: 0,
        num_columns: n,
    });
    for r in &t.rows {
        for (i, v) in r.iter().enumerate() {
            load(&mut b, v, vals + i as i32);
        }
        b.add(Insn::MakeRecord {
            start: vals,
            count: n,
            dest: rec,
            affinities: vec![],
        });
        b.add(Insn::NewRowid {
            cursor,
            dest: rowid,
            prev_rowid: None,
        });
        b.add(Insn::Insert {
            cursor,
            data: rec,
            rowid,
        });
    }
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
            dest: vals + i,
        });
    }
    b.add(Insn::ResultRow {
        start: vals,
        count: n,
    });
    b.add(Insn::Next {
        cursor,
        target: top,
    });
    b.resolve_label(end);
    b.add(Insn::Halt);
    let mut p = b.finish(n as u16).unwrap();
    let mut got = Vec::new();
    while p.step().unwrap() == StepResult::Row {
        got.push((0..n).map(|i| p.column_value(i)).collect::<Vec<_>>());
    }
    drop(p);
    assert_eq!(got, t.rows, "read back through the write cursor");
    assert_eq!(select_all(&conn, t.columns), t.rows, "read back with SQL");
}
