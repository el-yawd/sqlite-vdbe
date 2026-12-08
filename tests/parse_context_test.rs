//! The Parse context created by `sqlite3_vdbe_create` must stay attached while
//! a program is built: SQLite reaches it through `v->pParse` to grow the opcode
//! array, to make and resolve labels, and to patch jumps in `finish`.

use sqlite_vdbe::{Connection, Insn, StepResult};

#[test]
fn large_programs_and_labels_work() {
    // Before the fix, the Parse context was detached after sqlite3_vdbe_create,
    // so growing the opcode array (more than ~40 instructions) and every label
    // call dereferenced a NULL pointer.
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let acc = b.alloc_register();
    let one = b.alloc_register();
    b.add(Insn::Integer {
        value: 0,
        dest: acc,
    });
    b.add(Insn::Integer {
        value: 1,
        dest: one,
    });
    for _ in 0..500 {
        // Forward jump over an instruction that would corrupt the sum.
        let skip = b.make_label();
        b.add(Insn::Add {
            lhs: acc,
            rhs: one,
            dest: acc,
        });
        b.add(Insn::Goto { target: skip });
        b.add(Insn::Integer {
            value: -1_000_000,
            dest: acc,
        });
        b.resolve_label(skip);
    }
    b.add(Insn::ResultRow {
        start: acc,
        count: 1,
    });
    b.add(Insn::Halt);
    let mut p = b.finish(1).unwrap();
    assert_eq!(p.step().unwrap(), StepResult::Row);
    assert_eq!(p.column_int(0), 500);
}

#[test]
fn dropping_an_unfinished_builder_is_clean() {
    let mut conn = Connection::open_in_memory().unwrap();
    for _ in 0..100 {
        let mut b = conn.new_program().unwrap();
        let _ = b.make_label();
        for _ in 0..100 {
            b.add(Insn::Noop);
        }
        drop(b);
    }
}
