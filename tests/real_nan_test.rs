//! A NaN loaded with `Real` is NULL, as with `bind` (SQLite has no NaN).
//! `ephyra_sql_oracle::loaded_values_round_trip` covers it with random bits.

use sqlite_vdbe::{Connection, Insn, StepResult, Value};

#[test]
fn real_nan_loads_null() {
    for bits in [
        f64::NAN.to_bits(),
        0x7ff0_0000_0000_0001,
        0xfff8_0000_0000_0000,
    ] {
        let mut conn = Connection::open_in_memory().unwrap();
        let mut b = conn.new_program().unwrap();
        let r = b.alloc_register();
        b.add(Insn::Real {
            value: f64::from_bits(bits),
            dest: r,
        });
        b.add(Insn::ResultRow { start: r, count: 1 });
        b.add(Insn::Halt);
        let mut p = b.finish(1).unwrap();
        assert_eq!(p.instructions()[1].opcode, "Null");
        assert_eq!(p.step().unwrap(), StepResult::Row);
        assert_eq!(p.column_value(0), Value::Null, "bits {bits:#x}");
    }
}
