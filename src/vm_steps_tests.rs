//! `Program::vm_steps` with a small `STEP_BLOCK` (64 steps under `cfg(test)`),
//! so that short programs cross many blocks: the count must stay exact across
//! blocks and across `step` calls. `tests/vm_steps_test.rs` runs the real
//! block size, past 2^32 steps.

use crate::{CmpFlags, Connection, Insn, Program, StepResult};

/// `for i in 1..=iterations { (output i) }`: two steps per iteration (AddImm,
/// Lt), three when every iteration outputs a row.
fn counting_loop(conn: &mut Connection, iterations: i64, rows: bool) -> Program {
    let mut b = conn.new_program().unwrap();
    let (i, n) = (b.alloc_register(), b.alloc_register());
    b.add(Insn::Integer { value: 0, dest: i });
    b.add(Insn::Int64 {
        value: iterations,
        dest: n,
    });
    let top = b.label_here();
    b.add(Insn::AddImm { dest: i, value: 1 });
    if rows {
        b.add(Insn::ResultRow { start: i, count: 1 });
    }
    b.add(Insn::Lt {
        lhs: i,
        rhs: n,
        target: top,
        flags: CmpFlags::default(),
    });
    b.add(Insn::Halt);
    b.finish(u16::from(rows)).unwrap()
}

fn run(p: &mut Program) -> u64 {
    let before = p.vm_steps();
    while let StepResult::Row = p.step().unwrap() {}
    p.vm_steps() - before
}

#[test]
fn counts_every_step_across_blocks() {
    let mut conn = Connection::open_in_memory().unwrap();
    let base = run(&mut counting_loop(&mut conn, 1, false));
    for iterations in 1..=2000 {
        let mut p = counting_loop(&mut conn, iterations, false);
        assert_eq!(p.vm_steps(), 0);
        assert_eq!(
            run(&mut p),
            base + 2 * (iterations as u64 - 1),
            "{iterations} iterations"
        );
    }
}

#[test]
fn counts_across_step_calls() {
    // One `step` call per iteration, each ending part way into a block.
    let mut conn = Connection::open_in_memory().unwrap();
    for iterations in [1, 2, 63, 64, 65, 500, 4096] {
        let mut p = counting_loop(&mut conn, iterations, true);
        let mut rows = 0;
        let mut first = None;
        while let StepResult::Row = p.step().unwrap() {
            rows += 1;
            let first = *first.get_or_insert(p.vm_steps());
            assert_eq!(
                p.vm_steps(),
                first + 3 * (rows - 1),
                "row {rows} of {iterations}"
            );
        }
        assert_eq!(rows, iterations as u64);
        // The last Lt falls through to Halt.
        assert_eq!(p.vm_steps(), first.unwrap() + 3 * (rows - 1) + 2);
    }
}

#[test]
fn reset_keeps_the_count() {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut p = counting_loop(&mut conn, 1000, false);
    let once = run(&mut p);
    p.reset();
    assert_eq!(run(&mut p), once);
    assert_eq!(p.vm_steps(), 2 * once);
}

#[test]
fn programs_on_one_connection_count_separately() {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut a = counting_loop(&mut conn, 300, true);
    let mut b = counting_loop(&mut conn, 300, true);
    let (alone_a, alone_b) = {
        let mut conn = Connection::open_in_memory().unwrap();
        (
            run(&mut counting_loop(&mut conn, 300, true)),
            run(&mut counting_loop(&mut conn, 300, true)),
        )
    };
    // Interleave their steps.
    loop {
        let ra = a.step().unwrap();
        let rb = b.step().unwrap();
        if ra == StepResult::Done && rb == StepResult::Done {
            break;
        }
    }
    assert_eq!((a.vm_steps(), b.vm_steps()), (alone_a, alone_b));
}

#[test]
fn counts_prepared_sql() {
    let conn = Connection::open_in_memory().unwrap();
    let sql = "WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM c WHERE x < 1000) \
               SELECT count(*) FROM c";
    let mut p = conn.prepare(sql).unwrap();
    assert_eq!(p.vm_steps(), 0);
    assert!(run(&mut p) > 1000);
}
