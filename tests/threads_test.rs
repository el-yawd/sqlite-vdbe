//! Separate connections on separate threads must not race inside SQLite.

use sqlite_vdbe::{Connection, Insn, StepResult};

#[test]
fn connections_on_separate_threads_do_not_race() {
    // With SQLITE_THREADSAFE=0 this intermittently crashed: SQLite's global
    // state (init, allocator, page cache) was shared unsynchronized.
    let threads: Vec<_> = (0..8)
        .map(|t| {
            std::thread::spawn(move || {
                for i in 0..200i64 {
                    let n = t * 1000 + i;
                    let mut conn = Connection::open_in_memory().unwrap();
                    let mut b = conn.new_program().unwrap();
                    let (a, two, out) =
                        (b.alloc_register(), b.alloc_register(), b.alloc_register());
                    b.add(Insn::Int64 { value: n, dest: a });
                    b.add(Insn::Integer {
                        value: 2,
                        dest: two,
                    });
                    b.add(Insn::Multiply {
                        lhs: a,
                        rhs: two,
                        dest: out,
                    });
                    b.add(Insn::ResultRow {
                        start: out,
                        count: 1,
                    });
                    b.add(Insn::Halt);
                    let mut p = b.finish(1).unwrap();
                    assert_eq!(p.step().unwrap(), StepResult::Row);
                    assert_eq!(p.column_int64(0), n * 2);
                }
            })
        })
        .collect();
    for t in threads {
        t.join().unwrap();
    }
}
