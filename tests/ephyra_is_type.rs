//! Property tests (ephyra): `IsTypeReg` and `IsType` jump exactly when the
//! value's type is in the mask (0x01 INTEGER, 0x02 REAL, 0x04 TEXT, 0x08
//! BLOB, 0x10 NULL); for `IsType`, a column past the end of the row is NULL.

use ephyra::gens;
use ephyra::prelude::*;
use sqlite_vdbe::{Connection, Insn, ProgramBuilder, Reg, StepResult, Value as V};

fn value(g: &mut Source) -> V {
    match g.index(5) {
        0 => V::Null,
        1 => V::Integer(g.draw(&gens::edges(i64::MIN..=i64::MAX))),
        2 => V::Real(g.draw(&gens::f64_range(-1e6..=1e6))),
        3 => V::Text(["", "a", "12", "text"][g.index(4)].to_string()),
        _ => V::Blob(g.draw(&gens::vec(gens::int(0u8..=255)).len(0..=3))),
    }
}

fn type_bit(v: &V) -> u16 {
    match v {
        V::Integer(_) => 0x01,
        V::Real(_) => 0x02,
        V::Text(_) => 0x04,
        V::Blob(_) => 0x08,
        V::Null => 0x10,
    }
}

fn load(b: &mut ProgramBuilder, v: &V, dest: Reg) {
    b.add(match v {
        V::Null => Insn::Null { dest, count: 1 },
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

/// Emit `jump` (an IsType or IsTypeReg to `target`) and return 1 in `out` if
/// it jumped, 0 if not.
fn jumped(b: &mut ProgramBuilder, out: Reg, jump: impl FnOnce(sqlite_vdbe::Label) -> Insn) {
    let (yes, done) = (b.make_label(), b.make_label());
    b.add(jump(yes));
    b.add(Insn::Integer {
        value: 0,
        dest: out,
    });
    b.add(Insn::Goto { target: done });
    b.resolve_label(yes);
    b.add(Insn::Integer {
        value: 1,
        dest: out,
    });
    b.resolve_label(done);
}

#[derive(Clone, Debug, PartialEq)]
struct RegCase {
    value: V,
    mask: u16,
}

fn reg_case(g: &mut Source) -> RegCase {
    RegCase {
        value: value(g),
        mask: g.int(0u16..=0x1f),
    }
}

fn reg_cases() -> BoxGen<RegCase> {
    reg_case.boxed()
}

#[ephyra::test(gen = reg_cases(), tests = 3000)]
fn is_type_reg_jumps_on_the_value_type(c: RegCase) {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let (src, out) = (b.alloc_register(), b.alloc_register());
    load(&mut b, &c.value, src);
    jumped(&mut b, out, |target| Insn::IsTypeReg {
        src,
        target,
        type_mask: c.mask,
    });
    b.add(Insn::ResultRow {
        start: out,
        count: 1,
    });
    b.add(Insn::Halt);
    let mut p = b.finish(1).unwrap();
    assert_eq!(p.step().unwrap(), StepResult::Row);
    let expected = c.mask & type_bit(&c.value) != 0;
    assert_eq!(p.column_int(0) == 1, expected, "{c:?}");
}

/// A row of `values` in a table whose cursor has `columns` columns (at least
/// as many), and an IsType on `column` with `mask`.
#[derive(Clone, Debug, PartialEq)]
struct RowCase {
    values: Vec<V>,
    columns: usize,
    column: usize,
    mask: u16,
}

fn row_case(g: &mut Source) -> RowCase {
    let n = g.int(1usize..=4);
    let columns = g.int(n..=n + 2);
    RowCase {
        values: (0..n).map(|_| value(g)).collect(),
        columns,
        column: g.index(columns),
        mask: g.int(0u16..=0x1f),
    }
}

fn row_cases() -> BoxGen<RowCase> {
    row_case.boxed()
}

#[ephyra::test(gen = row_cases(), tests = 3000)]
fn is_type_reads_the_row_and_null_past_its_end(c: RowCase) {
    let n = c.values.len() as i32;
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let cursor = b.alloc_cursor();
    let vals = b.alloc_registers(n);
    let (rec, rowid, scratch, out) = (
        b.alloc_register(),
        b.alloc_register(),
        b.alloc_register(),
        b.alloc_register(),
    );
    b.add(Insn::OpenEphemeral {
        cursor,
        num_columns: c.columns as i32,
    });
    for (i, v) in c.values.iter().enumerate() {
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
    let empty = b.make_label();
    b.add(Insn::Rewind {
        cursor,
        target: empty,
    });
    // Decode the whole row first, as IsType requires.
    b.add(Insn::Column {
        cursor,
        column: c.columns as i32 - 1,
        dest: scratch,
    });
    jumped(&mut b, out, |target| Insn::IsType {
        cursor,
        target,
        column: c.column as i32,
        type_mask: c.mask,
    });
    b.add(Insn::ResultRow {
        start: out,
        count: 1,
    });
    b.resolve_label(empty);
    b.add(Insn::Halt);
    let mut p = b.finish(1).unwrap();
    assert_eq!(p.step().unwrap(), StepResult::Row);
    let ty = c.values.get(c.column).map_or(0x10, type_bit);
    assert_eq!(p.column_int(0) == 1, c.mask & ty != 0, "{c:?}");
}
