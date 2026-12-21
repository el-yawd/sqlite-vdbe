//! `Program::vm_steps` counts every instruction executed, in 64 bits.

use sqlite_vdbe::{CmpFlags, Connection, Insn, Program, StepResult};

/// `for i in 1..=iterations {}`: two steps per iteration (AddImm, Lt).
fn counting_loop(conn: &mut Connection, iterations: i64) -> Program {
    let mut b = conn.new_program().unwrap();
    let (i, n) = (b.alloc_register(), b.alloc_register());
    b.add(Insn::Integer { value: 0, dest: i });
    b.add(Insn::Int64 {
        value: iterations,
        dest: n,
    });
    let top = b.label_here();
    b.add(Insn::AddImm { dest: i, value: 1 });
    b.add(Insn::Lt {
        lhs: i,
        rhs: n,
        target: top,
        flags: CmpFlags::default(),
    });
    b.add(Insn::Halt);
    b.finish(0).unwrap()
}

fn run(p: &mut Program) -> u64 {
    let before = p.vm_steps();
    while let StepResult::Row = p.step().unwrap() {}
    p.vm_steps() - before
}

#[test]
fn counts_two_steps_per_iteration() {
    let mut conn = Connection::open_in_memory().unwrap();
    let base = run(&mut counting_loop(&mut conn, 1));
    for iterations in [2, 10, 1000, 1_000_000] {
        let steps = run(&mut counting_loop(&mut conn, iterations));
        assert_eq!(steps, base + 2 * (iterations as u64 - 1));
    }
}

/// SQLite's own counter is 32 bits and wraps after 2^32 steps; this one
/// doesn't. Slow (about 4.3 billion steps), so run it with
/// `cargo test --release --test vm_steps_test -- --ignored`.
#[test]
#[ignore]
fn counts_past_32_bits() {
    let mut conn = Connection::open_in_memory().unwrap();
    let base = run(&mut counting_loop(&mut conn, 1));
    let iterations = (1i64 << 31) + 1000;
    let steps = run(&mut counting_loop(&mut conn, iterations));
    assert!(steps > 1 << 32);
    assert_eq!(steps, base + 2 * (iterations as u64 - 1));
}
