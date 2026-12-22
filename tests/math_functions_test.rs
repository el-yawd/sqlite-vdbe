//! The bundled SQLite has its math functions (SQLITE_ENABLE_MATH_FUNCTIONS),
//! in SQL and from a built program.

use sqlite_vdbe::{Connection, Insn, StepResult, Value};

#[test]
fn math_functions_in_sql() {
    let conn = Connection::open_in_memory().unwrap();
    let mut stmt = conn
        .prepare("SELECT sqrt(16), floor(-2.5), pow(2, 10), ln(1), mod(7, 3), sqrt(-1)")
        .unwrap();
    assert_eq!(stmt.step().unwrap(), StepResult::Row);
    let got: Vec<Value> = (0..6).map(|i| stmt.column_value(i)).collect();
    use Value::{Null, Real};
    assert_eq!(
        got,
        [
            Real(4.0),
            Real(-3.0),
            Real(1024.0),
            Real(0.0),
            Real(1.0),
            Null
        ]
    );
}

#[test]
fn math_function_from_a_built_program() {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let x = b.alloc_register();
    let out = b.alloc_register();
    b.add(Insn::Real {
        value: 2.0,
        dest: x,
    });
    b.add(Insn::Function {
        name: "sqrt".into(),
        args: x,
        num_args: 1,
        dest: out,
    });
    b.add(Insn::ResultRow {
        start: out,
        count: 1,
    });
    b.add(Insn::Halt);
    let mut p = b.finish(1).unwrap();
    assert_eq!(p.step().unwrap(), StepResult::Row);
    assert_eq!(p.column_value(0), Value::Real(2f64.sqrt()));
}
