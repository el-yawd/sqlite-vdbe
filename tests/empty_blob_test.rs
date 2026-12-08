//! A zero-length BLOB reads back as an empty blob, not as NULL.
//! `sqlite3_column_blob` returns a NULL pointer for one, so the column type
//! has to decide.

use sqlite_vdbe::{Connection, StepResult, Value};

#[test]
fn bound_empty_blob_reads_back_empty() {
    let conn = Connection::open_in_memory().unwrap();
    let mut s = conn.prepare("SELECT ?1").unwrap();
    s.bind(1, &Value::Blob(Vec::new())).unwrap();
    assert_eq!(s.step().unwrap(), StepResult::Row);
    assert_eq!(s.column_blob(0), Some(&[][..]));
    assert_eq!(s.column_value(0), Value::Blob(Vec::new()));
}

#[test]
fn sql_empty_blob_reads_back_empty() {
    let conn = Connection::open_in_memory().unwrap();
    let mut s = conn
        .prepare("SELECT x'', zeroblob(0), NULL, x'00ff'")
        .unwrap();
    assert_eq!(s.step().unwrap(), StepResult::Row);
    assert_eq!(s.column_value(0), Value::Blob(Vec::new()));
    assert_eq!(s.column_value(1), Value::Blob(Vec::new()));
    // NULL is still NULL.
    assert_eq!(s.column_blob(2), None);
    assert_eq!(s.column_value(2), Value::Null);
    assert_eq!(s.column_value(3), Value::Blob(vec![0x00, 0xff]));
}
