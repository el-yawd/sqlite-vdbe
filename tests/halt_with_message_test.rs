//! `Insn::HaltWithMessage` halts with an error code and a P4 message.

use sqlite_vdbe::{Connection, Insn};

#[test]
fn halt_with_message_reports_message_and_code() {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    b.add(Insn::HaltWithMessage {
        error_code: 1,
        on_error: 2,
        message: "boom: custom failure".to_string(),
    });
    let mut p = b.finish(0).unwrap();
    let err = p.step().unwrap_err();
    assert_eq!(err.sqlite_code(), Some(1));
    assert!(err.to_string().contains("boom: custom failure"), "{err}");
}

#[test]
fn halt_with_message_shows_in_listing() {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    b.add(Insn::HaltWithMessage {
        error_code: 1,
        on_error: 2,
        message: "boom".to_string(),
    });
    let p = b.finish(0).unwrap();
    let halt = p
        .instructions()
        .iter()
        .find(|i| i.opcode == "Halt")
        .unwrap();
    assert_eq!((halt.p1, halt.p2, halt.p4.as_str()), (1, 2, "boom"));
}
