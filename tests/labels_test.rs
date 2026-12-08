//! Labels work wherever an instruction takes a jump target. SQLite itself
//! resolves them only in P2 of opcodes flagged as jumps; the crate resolves
//! the rest (Jump's P1/P3, InitCoroutine's P3, and the P2 of SorterCompare,
//! SequenceTest and SeekScan). `tests/ephyra_sorter.rs` covers `Jump` after
//! `Compare` and `SorterCompare`.

use sqlite_vdbe::{Connection, Insn, KeyInfo, StepResult};

#[test]
fn jump_takes_labels_in_all_three_targets() {
    for (l, r, expected) in [(1, 2, -1), (2, 2, 0), (3, 2, 1)] {
        let mut conn = Connection::open_in_memory().unwrap();
        let mut b = conn.new_program().unwrap();
        let (lhs, rhs, out) = (b.alloc_register(), b.alloc_register(), b.alloc_register());
        b.add(Insn::Integer {
            value: l,
            dest: lhs,
        });
        b.add(Insn::Integer {
            value: r,
            dest: rhs,
        });
        let (lt, eq, gt, done) = (
            b.make_label(),
            b.make_label(),
            b.make_label(),
            b.make_label(),
        );
        b.add(Insn::Compare {
            lhs,
            rhs,
            key_info: KeyInfo::new(1),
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
        assert_eq!(p.column_int(0), expected, "{l} vs {r}");
    }
}

#[test]
fn init_coroutine_takes_a_label_as_entry_point() {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let (co, x) = (b.alloc_register(), b.alloc_register());
    let (entry, after) = (b.make_label(), b.make_label());
    // P2 jumps over the coroutine body; P3 is where the coroutine starts.
    b.add(Insn::InitCoroutine {
        coroutine: co,
        target: after,
        end: entry,
    });
    b.resolve_label(entry);
    b.add(Insn::Integer { value: 7, dest: x });
    b.add(Insn::Yield { coroutine: co });
    b.add(Insn::EndCoroutine { coroutine: co });
    b.resolve_label(after);
    b.add(Insn::Yield { coroutine: co });
    b.add(Insn::ResultRow { start: x, count: 1 });
    b.add(Insn::Halt);
    let mut p = b.finish(1).unwrap();
    assert_eq!(p.step().unwrap(), StepResult::Row);
    assert_eq!(p.column_int(0), 7);
}

#[test]
fn sequence_test_takes_a_label() {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let sorter = b.alloc_cursor();
    let out = b.alloc_registers(2);
    b.add(Insn::SorterOpen {
        cursor: sorter,
        key_info: KeyInfo::new(1),
    });
    // Jumps the first time only.
    for i in 0..2 {
        let (jumped, done) = (b.make_label(), b.make_label());
        b.add(Insn::SequenceTest {
            cursor: sorter,
            target: jumped,
        });
        b.add(Insn::Integer {
            value: 0,
            dest: out + i,
        });
        b.add(Insn::Goto { target: done });
        b.resolve_label(jumped);
        b.add(Insn::Integer {
            value: 1,
            dest: out + i,
        });
        b.resolve_label(done);
    }
    b.add(Insn::ResultRow {
        start: out,
        count: 2,
    });
    b.add(Insn::Halt);
    let mut p = b.finish(2).unwrap();
    assert_eq!(p.step().unwrap(), StepResult::Row);
    assert_eq!((p.column_int(0), p.column_int(1)), (1, 0));
}
