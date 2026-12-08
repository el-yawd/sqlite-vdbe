//! Strings with a NUL byte. `String8` takes a NUL-terminated P4, so such a
//! string is loaded with `String` (P4 with its length in P1) instead. Any
//! other P4 string that can't be passed to SQLite makes `finish` fail
//! rather than being dropped.

use sqlite_vdbe::{Connection, Error, Insn, P4, RawOpcode, StepResult, Value};

fn load(value: &str) -> (Value, Vec<(String, i32)>) {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let r = b.alloc_register();
    b.add(Insn::String8 {
        value: value.to_string(),
        dest: r,
    });
    b.add(Insn::ResultRow { start: r, count: 1 });
    b.add(Insn::Halt);
    let mut p = b.finish(1).unwrap();
    let listing = p
        .instructions()
        .iter()
        .map(|i| (i.opcode.clone(), i.p1))
        .collect();
    assert_eq!(p.step().unwrap(), StepResult::Row);
    (p.column_value(0), listing)
}

#[test]
fn string8_with_nul_loads_the_whole_string() {
    for s in ["\0", "a\0b", "\0\0x", "é\0ü", "trailing\0"] {
        let (v, listing) = load(s);
        assert_eq!(v, Value::Text(s.to_string()), "{s:?}");
        // Emitted as `String` with the byte length in P1.
        assert_eq!(listing[1], ("String".to_string(), s.len() as i32), "{s:?}");
    }
}

#[test]
fn string8_without_nul_is_unchanged() {
    for s in ["", "abc", "é"] {
        let (v, listing) = load(s);
        assert_eq!(v, Value::Text(s.to_string()));
        assert_eq!(listing[1].0, "String8");
    }
}

#[test]
fn other_p4_strings_with_nul_fail_finish() {
    let mut conn = Connection::open_in_memory().unwrap();

    let mut b = conn.new_program().unwrap();
    b.add(Insn::HaltWithMessage {
        error_code: 1,
        on_error: 2,
        message: "bad\0message".to_string(),
    });
    assert!(matches!(b.finish(0), Err(Error::NulError(_))));

    let mut b = conn.new_program().unwrap();
    b.add(Insn::Raw {
        opcode: RawOpcode::Halt,
        p1: 1,
        p2: 2,
        p3: 0,
        p4: P4::String("x\0".to_string()),
        p5: 0,
    });
    assert!(matches!(b.finish(0), Err(Error::NulError(_))));
}
