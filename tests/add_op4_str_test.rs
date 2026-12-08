//! `ProgramBuilder::add_op4_str` must hand SQLite a string it can free.

use sqlite_vdbe::{Connection, Insn, RawOpcode, StepResult};

#[test]
fn add_op4_str_does_not_double_free() {
    // Before the fix the CString was dropped by Rust and later freed by SQLite.
    for _ in 0..200 {
        let mut conn = Connection::open_in_memory().unwrap();
        let mut b = conn.new_program().unwrap();
        let r = b.alloc_register();
        b.add_op4_str(RawOpcode::String8, 0, r, 0, "hello world")
            .unwrap();
        b.add(Insn::ResultRow { start: r, count: 1 });
        b.add(Insn::Halt);
        let mut p = b.finish(1).unwrap();
        assert_eq!(p.step().unwrap(), StepResult::Row);
        assert_eq!(p.column_text(0), Some("hello world"));
    }
}
