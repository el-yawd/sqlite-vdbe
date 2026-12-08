//! Values this crate copies from SQLite's internals must match the bundled
//! SQLite. They change between SQLite versions (opcode numbers, P4 types), and
//! a stale copy fails silently: a wrong opcode or P4 type runs the wrong
//! instruction or misreads a pointer. Run this after updating SQLite.

use std::ffi::{CStr, CString};

use crate::ffi;

fn sqlite_constant(name: &str) -> i32 {
    let c = CString::new(name).unwrap();
    let mut v = 0;
    let rc = unsafe { ffi::sqlite3_vdbe_constant(c.as_ptr(), &mut v) };
    assert_eq!(rc, ffi::SQLITE_OK, "SQLite doesn't know {name}");
    v
}

/// `(name, value)` of every `RawOpcode` variant, read from the source.
fn raw_opcodes() -> Vec<(String, i32)> {
    let src = include_str!("insn.rs");
    let start = src.find("pub enum RawOpcode {").unwrap();
    let body = &src[start..start + src[start..].find("\n}").unwrap()];
    body.lines()
        .filter_map(|l| {
            let (name, val) = l.trim().trim_end_matches(',').split_once(" = ")?;
            Some((name.to_string(), val.parse().ok()?))
        })
        .collect()
}

#[test]
fn raw_opcodes_match_sqlite() {
    let ops = raw_opcodes();
    let count = sqlite_constant("OPCODE_COUNT");
    // Every opcode SQLite has, exactly once, so none is missing.
    let mut values: Vec<i32> = ops.iter().map(|(_, v)| *v).collect();
    values.sort();
    assert_eq!(values, (0..count).collect::<Vec<_>>());
    for (name, value) in &ops {
        let sqlite = unsafe { CStr::from_ptr(ffi::sqlite3OpcodeName(*value)) };
        assert_eq!(
            sqlite.to_str().unwrap(),
            name,
            "RawOpcode::{name} = {value}"
        );
    }
}

#[test]
fn raw_opcode_enum_agrees_with_its_source() {
    // The parsed values are the compiled ones (spot check through the enum).
    let ops = raw_opcodes();
    let find = |n: &str| ops.iter().find(|(name, _)| name == n).unwrap().1;
    use crate::RawOpcode;
    assert_eq!(RawOpcode::Int64 as i32, find("Int64"));
    assert_eq!(RawOpcode::Real as i32, find("Real"));
    assert_eq!(RawOpcode::Halt as i32, find("Halt"));
    assert_eq!(RawOpcode::Abortable as i32, find("Abortable"));
}

#[test]
fn p4_types_match_sqlite() {
    let mirrored = [
        ("P4_NOTUSED", ffi::P4_NOTUSED),
        ("P4_TRANSIENT", ffi::P4_TRANSIENT),
        ("P4_STATIC", ffi::P4_STATIC),
        ("P4_COLLSEQ", ffi::P4_COLLSEQ),
        ("P4_INT32", ffi::P4_INT32),
        ("P4_SUBPROGRAM", ffi::P4_SUBPROGRAM),
        ("P4_TABLE", ffi::P4_TABLE),
        ("P4_INDEX", ffi::P4_INDEX),
        ("P4_DYNAMIC", ffi::P4_DYNAMIC),
        ("P4_FUNCDEF", ffi::P4_FUNCDEF),
        ("P4_KEYINFO", ffi::P4_KEYINFO),
        ("P4_EXPR", ffi::P4_EXPR),
        ("P4_MEM", ffi::P4_MEM),
        ("P4_VTAB", ffi::P4_VTAB),
        ("P4_INTARRAY", ffi::P4_INTARRAY),
        ("P4_FUNCCTX", ffi::P4_FUNCCTX),
        ("P4_TABLEREF", ffi::P4_TABLEREF),
        ("P4_SUBRTNSIG", ffi::P4_SUBRTNSIG),
    ];
    for (name, value) in mirrored {
        assert_eq!(value, sqlite_constant(name), "ffi::{name}");
    }
}

#[test]
fn c_helpers_run_a_program() {
    // vdbe_rust.c's self-test builds and runs a program computing 42.
    let conn = crate::Connection::open_in_memory().unwrap();
    assert_eq!(unsafe { ffi::sqlite3_vdbe_test_simple(conn.raw_ptr()) }, 42);
}

#[test]
fn result_codes_match_sqlite() {
    use crate::codes::*;
    let pairs = [
        (SQLITE_OK, ffi::SQLITE_OK),
        (SQLITE_ERROR, ffi::SQLITE_ERROR),
        (SQLITE_INTERNAL, ffi::SQLITE_INTERNAL),
        (SQLITE_PERM, ffi::SQLITE_PERM),
        (SQLITE_ABORT, ffi::SQLITE_ABORT),
        (SQLITE_BUSY, ffi::SQLITE_BUSY),
        (SQLITE_LOCKED, ffi::SQLITE_LOCKED),
        (SQLITE_NOMEM, ffi::SQLITE_NOMEM),
        (SQLITE_READONLY, ffi::SQLITE_READONLY),
        (SQLITE_INTERRUPT, ffi::SQLITE_INTERRUPT),
        (SQLITE_IOERR, ffi::SQLITE_IOERR),
        (SQLITE_CORRUPT, ffi::SQLITE_CORRUPT),
        (SQLITE_NOTFOUND, ffi::SQLITE_NOTFOUND),
        (SQLITE_FULL, ffi::SQLITE_FULL),
        (SQLITE_CANTOPEN, ffi::SQLITE_CANTOPEN),
        (SQLITE_PROTOCOL, ffi::SQLITE_PROTOCOL),
        (SQLITE_EMPTY, ffi::SQLITE_EMPTY),
        (SQLITE_SCHEMA, ffi::SQLITE_SCHEMA),
        (SQLITE_TOOBIG, ffi::SQLITE_TOOBIG),
        (SQLITE_CONSTRAINT, ffi::SQLITE_CONSTRAINT),
        (SQLITE_MISMATCH, ffi::SQLITE_MISMATCH),
        (SQLITE_MISUSE, ffi::SQLITE_MISUSE),
        (SQLITE_NOLFS, ffi::SQLITE_NOLFS),
        (SQLITE_AUTH, ffi::SQLITE_AUTH),
        (SQLITE_FORMAT, ffi::SQLITE_FORMAT),
        (SQLITE_RANGE, ffi::SQLITE_RANGE),
        (SQLITE_NOTADB, ffi::SQLITE_NOTADB),
    ];
    for (ours, sqlite) in pairs {
        assert_eq!(ours, sqlite);
    }
    // And the compiled SQLite agrees with the header values.
    let conn = crate::Connection::open_in_memory().unwrap();
    let mut s = conn.prepare("SELECT * FROM no_such_table");
    assert!(matches!(
        s,
        Err(crate::Error::Sqlite {
            code: SQLITE_ERROR,
            ..
        })
    ));
    s = conn.prepare("SELECT 1");
    assert!(s.is_ok());
}
