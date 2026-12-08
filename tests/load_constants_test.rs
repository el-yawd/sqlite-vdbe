//! `Int64` and `Real` carry their value in P1 (low 32 bits) and P3 (high 32
//! bits). Check that every bit pattern survives the round trip.

use sqlite_vdbe::{Connection, Insn, Reg, StepResult, Value};

fn load(insn: impl Fn(Reg) -> Insn) -> Value {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let r = b.alloc_register();
    b.add(insn(r));
    b.add(Insn::ResultRow { start: r, count: 1 });
    b.add(Insn::Halt);
    let mut p = b.finish(1).unwrap();
    assert_eq!(p.step().unwrap(), StepResult::Row);
    p.column_value(0)
}

#[test]
fn int64_round_trips() {
    for value in [
        0,
        1,
        -1,
        42,
        i32::MAX as i64,
        i32::MIN as i64,
        i32::MAX as i64 + 1,
        u32::MAX as i64,
        1 << 32,
        -(1 << 32),
        0x1234_5678_9abc_def0,
        i64::MAX,
        i64::MIN,
    ] {
        assert_eq!(
            load(|dest| Insn::Int64 { value, dest }),
            Value::Integer(value)
        );
    }
}

#[test]
fn real_round_trips() {
    for value in [
        0.0,
        -0.0,
        1.5,
        -2.25,
        0.1,
        1e308,
        -1e-308,
        f64::MIN_POSITIVE,
        f64::MAX,
        f64::MIN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        5e-324,
    ] {
        match load(|dest| Insn::Real { value, dest }) {
            Value::Real(got) => assert_eq!(got.to_bits(), value.to_bits(), "{value}"),
            other => panic!("{value}: got {other:?}"),
        }
    }
}
