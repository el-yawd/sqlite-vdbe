//! Tests for Program display functionality (EXPLAIN format)

use sqlite_vdbe::{Connection, Insn};

#[test]
fn test_program_explain_display() {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut builder = conn.new_program().unwrap();

    let r1 = builder.alloc_register();
    let r2 = builder.alloc_register();

    // Laid out like SQLite's `explain select 1 + 1;`: jump to the constants,
    // load them, jump back to the body. (The Init at address 0 is the one
    // every program starts with.)
    let (constants, body) = (builder.make_label(), builder.make_label());
    builder.add_with_comment(Insn::Goto { target: constants }, "Start at 5");
    builder.resolve_label(body);
    builder.add_with_comment(
        Insn::Add {
            lhs: r2,
            rhs: r2,
            dest: r1,
        },
        "r[1]=r[2]+r[2]",
    );
    builder.add_with_comment(
        Insn::ResultRow {
            start: r1,
            count: 1,
        },
        "output=r[1]",
    );
    builder.add(Insn::Halt);
    builder.resolve_label(constants);
    builder.add_with_comment(Insn::Integer { value: 1, dest: r2 }, "r[2]=1");
    builder.add_with_comment(Insn::Goto { target: body }, "select 1 + 1;");

    let program = builder.finish(1).unwrap();
    insta::assert_snapshot!(program.to_string());
}

#[test]
fn test_program_instructions_accessor() {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut builder = conn.new_program().unwrap();

    let r1 = builder.alloc_register();

    builder.add_with_comment(
        Insn::Integer {
            value: 42,
            dest: r1,
        },
        "the answer",
    );
    builder.add(Insn::ResultRow {
        start: r1,
        count: 1,
    });
    builder.add(Insn::Halt);

    let program = builder.finish(1).unwrap();
    let instructions = program.instructions();

    // Index == address. Address 0 is the Init that every program starts with,
    // and the program ends with the setup block that sets registers to NULL.
    assert_eq!(instructions.len(), 6);
    assert_eq!(instructions[0].opcode, "Init");
    assert_eq!(instructions[1].opcode, "Integer");
    assert_eq!(instructions[1].p1, 42);
    assert_eq!(instructions[1].p2, r1.index());
    assert_eq!(instructions[1].comment, "the answer");

    assert_eq!(instructions[2].opcode, "ResultRow");
    assert_eq!(instructions[3].opcode, "Halt");
    assert_eq!(instructions[4].opcode, "Null");
    assert_eq!(instructions[5].opcode, "Goto");
}
