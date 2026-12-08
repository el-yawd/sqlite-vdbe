//! Registers start NULL. SQLite itself leaves them undefined (MEM_Undefined)
//! until written, and reading one returned whatever the uninitialized value
//! pointed at, so `finish` adds a setup block that sets them all to NULL.

use sqlite_vdbe::{Connection, Insn, StepResult, Value};

#[test]
fn unwritten_registers_read_null() {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let first = b.alloc_registers(5);
    b.add(Insn::ResultRow {
        start: first,
        count: 5,
    });
    b.add(Insn::Halt);
    let mut p = b.finish(5).unwrap();
    assert_eq!(p.step().unwrap(), StepResult::Row);
    for i in 0..5 {
        assert_eq!(
            p.column_value(i),
            Value::Null,
            "register {}",
            (first + i).index()
        );
    }
}

#[test]
fn registers_are_null_again_after_reset() {
    // Row 1: r (unwritten). Then r = 7. Row 2: r.
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let r = b.alloc_register();
    b.add(Insn::ResultRow { start: r, count: 1 });
    b.add(Insn::Integer { value: 7, dest: r });
    b.add(Insn::ResultRow { start: r, count: 1 });
    b.add(Insn::Halt);
    let mut p = b.finish(1).unwrap();
    for _ in 0..3 {
        assert_eq!(p.step().unwrap(), StepResult::Row);
        assert_eq!(p.column_value(0), Value::Null);
        assert_eq!(p.step().unwrap(), StepResult::Row);
        assert_eq!(p.column_value(0), Value::Integer(7));
        assert_eq!(p.step().unwrap(), StepResult::Done);
        p.reset();
    }
}

#[test]
fn setup_block_follows_the_program() {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let r = b.alloc_registers(3);
    b.add(Insn::Integer { value: 1, dest: r });
    b.add(Insn::Halt);
    let p = b.finish(0).unwrap();
    let ops: Vec<(&str, i32, i32, i32)> = p
        .instructions()
        .iter()
        .map(|i| (i.opcode.as_str(), i.p1, i.p2, i.p3))
        .collect();
    // The program keeps its addresses; Init jumps to the setup block, which
    // sets registers 1..=3 to NULL and jumps back to address 1.
    assert_eq!(
        ops,
        [
            ("Init", 0, 3, 0),
            ("Integer", 1, r.index(), 0),
            ("Halt", 0, 0, 0),
            ("Null", 0, 1, 3),
            ("Goto", 0, 1, 0),
        ]
    );
}

#[test]
fn programs_without_registers_have_no_setup_block() {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    b.add(Insn::Halt);
    let p = b.finish(0).unwrap();
    assert_eq!(p.instructions().len(), 2);
}
