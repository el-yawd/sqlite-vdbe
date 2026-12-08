//! `Connection::prepare` compiles SQL text; `Program::bind` binds its parameters.

use sqlite_vdbe::{Connection, StepResult, Value};

#[test]
fn prepare_and_bind() {
    let conn = Connection::open_in_memory().unwrap();
    let mut s = conn.prepare("SELECT ?1 + ?2, ?3, ?4, ?5, ?6").unwrap();
    s.bind(1, &Value::Integer(40)).unwrap();
    s.bind(2, &Value::Integer(2)).unwrap();
    s.bind(3, &Value::Text("txt".into())).unwrap();
    s.bind(4, &Value::Real(1.5)).unwrap();
    s.bind(5, &Value::Null).unwrap();
    s.bind(6, &Value::Blob(vec![0, 1, 2])).unwrap();
    assert_eq!(s.step().unwrap(), StepResult::Row);
    assert_eq!(s.column_value(0), Value::Integer(42));
    assert_eq!(s.column_value(1), Value::Text("txt".into()));
    assert_eq!(s.column_value(2), Value::Real(1.5));
    assert_eq!(s.column_value(3), Value::Null);
    assert_eq!(s.column_value(4), Value::Blob(vec![0, 1, 2]));
    assert_eq!(s.step().unwrap(), StepResult::Done);
    s.reset();
    s.bind(1, &Value::Integer(1)).unwrap();
    assert_eq!(s.step().unwrap(), StepResult::Row);
    assert_eq!(s.column_value(0), Value::Integer(3));
}

#[test]
fn bind_out_of_range_is_an_error() {
    let conn = Connection::open_in_memory().unwrap();
    let mut s = conn.prepare("SELECT ?1").unwrap();
    assert!(s.bind(2, &Value::Integer(1)).is_err());
}

#[test]
fn prepare_reports_syntax_errors() {
    let conn = Connection::open_in_memory().unwrap();
    let err = conn.prepare("SELEKT 1").err().expect("must fail");
    assert!(err.to_string().contains("syntax error"), "{err}");
}

#[test]
fn prepare_rejects_empty_sql() {
    let conn = Connection::open_in_memory().unwrap();
    assert!(conn.prepare("  -- nothing").is_err());
}
