//! `Program::step()` must report the error code and message a program halts with.

use sqlite_vdbe::{Connection, Insn, P4, RawOpcode};

#[test]
fn halt_error_message_and_code_are_reported() {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    // Halt P1=SQLITE_CONSTRAINT (19) P2=abort P4="boom: custom failure"
    b.add(Insn::Raw {
        opcode: RawOpcode::Halt,
        p1: 19,
        p2: 2,
        p3: 0,
        p4: P4::String("boom: custom failure".to_string()),
        p5: 0,
    });
    let mut p = b.finish(0).unwrap();
    let err = p.step().unwrap_err();
    assert_eq!(err.sqlite_code(), Some(19), "{err}");
    assert!(err.to_string().contains("boom: custom failure"), "{err}");
}
