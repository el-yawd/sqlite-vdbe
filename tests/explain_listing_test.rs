//! The listing (`Display` and `instructions()`) shows the program as SQLite runs it.

use sqlite_vdbe::{Affinity, CmpFlags, Connection, Insn};

#[test]
fn listing_shows_resolved_labels_and_p5() {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let end = b.make_label();
    let r = b.alloc_register();
    b.add(Insn::Integer { value: 1, dest: r });
    b.add(Insn::Eq {
        lhs: r,
        rhs: r,
        target: end,
        flags: CmpFlags::new().with_affinity(Affinity::Blob),
    });
    b.add(Insn::Integer { value: 2, dest: r });
    b.resolve_label(end);
    b.add(Insn::Halt);
    let p = b.finish(0).unwrap();
    let listing = p.to_string();
    let rows: Vec<Vec<&str>> = listing
        .lines()
        .skip(2)
        .map(|l| l.split_whitespace().collect())
        .collect();
    // Address 0 is the Init that sqlite3VdbeCreate adds; the builder's ops
    // follow, then the setup block that sets the registers to NULL.
    let ops: Vec<(&str, &str)> = rows.iter().map(|r| (r[0], r[1])).collect();
    assert_eq!(
        ops,
        [
            ("0", "Init"),
            ("1", "Integer"),
            ("2", "Eq"),
            ("3", "Integer"),
            ("4", "Halt"),
            ("5", "Null"),
            ("6", "Goto")
        ],
        "{listing}"
    );
    // addr opcode p1 p2 p3 p5: the label resolves to address 4 (the Halt), and
    // the comparison's flags show up in P5 (BLOB affinity, 0x41).
    assert_eq!(rows[2][3], "4", "{listing}");
    assert_eq!(rows[2][5], "65", "{listing}");
}

#[test]
fn instructions_are_indexed_by_address() {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let r = b.alloc_register();
    for i in 0..5 {
        b.add(Insn::Integer { value: i, dest: r });
    }
    b.add(Insn::Halt);
    let p = b.finish(0).unwrap();
    let ins = p.instructions();
    assert_eq!(ins.len(), 9); // with the Null and Goto of the setup block
    assert_eq!(ins[0].opcode, "Init");
    for i in 0..5 {
        assert_eq!(
            (ins[i + 1].opcode.as_str(), ins[i + 1].p1),
            ("Integer", i as i32)
        );
    }
    assert_eq!(ins[6].opcode, "Halt");
}
