//! P5 flags on the comparison instructions (`CmpFlags`): each flag is checked
//! by running the comparison on SQLite, not only by its encoding.

use sqlite_vdbe::{Affinity, CmpFlags, Connection, Insn, StepResult, Value};

#[derive(Clone, Copy, Debug)]
enum Op {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

fn cmp(op: Op, lhs: i32, rhs: i32, target: i32, flags: CmpFlags) -> Insn {
    match op {
        Op::Eq => Insn::Eq {
            lhs,
            rhs,
            target,
            flags,
        },
        Op::Ne => Insn::Ne {
            lhs,
            rhs,
            target,
            flags,
        },
        Op::Lt => Insn::Lt {
            lhs,
            rhs,
            target,
            flags,
        },
        Op::Le => Insn::Le {
            lhs,
            rhs,
            target,
            flags,
        },
        Op::Gt => Insn::Gt {
            lhs,
            rhs,
            target,
            flags,
        },
        Op::Ge => Insn::Ge {
            lhs,
            rhs,
            target,
            flags,
        },
    }
}

fn load(b: &mut sqlite_vdbe::ProgramBuilder, v: &Value, dest: i32) {
    match v {
        Value::Null => b.add(Insn::Null { dest, count: 0 }),
        Value::Integer(i) => b.add(Insn::Int64 { value: *i, dest }),
        Value::Real(r) => b.add(Insn::Real { value: *r, dest }),
        Value::Text(t) => b.add(Insn::String8 {
            value: t.clone(),
            dest,
        }),
        Value::Blob(_) => unimplemented!(),
    };
}

/// Run `lhs <op> rhs` with `flags`. Returns whether the jump was taken, and
/// the two operand registers after the comparison.
fn run(op: Op, lhs: Value, rhs: Value, flags: CmpFlags) -> (bool, Value, Value) {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let (l, r, out) = (b.alloc_register(), b.alloc_register(), b.alloc_register());
    load(&mut b, &lhs, l);
    load(&mut b, &rhs, r);
    b.add(Insn::Integer {
        value: 1,
        dest: out,
    });
    let taken = b.make_label();
    b.add(cmp(op, l, r, taken, flags));
    b.add(Insn::Integer {
        value: 0,
        dest: out,
    });
    b.resolve_label(taken);
    b.add(Insn::ResultRow { start: l, count: 3 });
    b.add(Insn::Halt);
    let mut p = b.finish(3).unwrap();
    assert_eq!(p.step().unwrap(), StepResult::Row);
    let res = (p.column_int(2) == 1, p.column_value(0), p.column_value(1));
    assert_eq!(p.step().unwrap(), StepResult::Done);
    res
}

fn int(i: i64) -> Value {
    Value::Integer(i)
}

fn text(s: &str) -> Value {
    Value::Text(s.to_string())
}

#[test]
fn p5_encoding() {
    assert_eq!(CmpFlags::default().p5(), 0);
    assert_eq!(CmpFlags::new(), CmpFlags::default());
    assert_eq!(CmpFlags::new().with_affinity(Affinity::Blob).p5(), 0x41);
    assert_eq!(CmpFlags::new().with_affinity(Affinity::Numeric).p5(), 0x43);
    assert_eq!(CmpFlags::new().jump_if_null().p5(), 0x10);
    assert_eq!(CmpFlags::new().null_eq().p5(), 0x80);
    assert_eq!(
        CmpFlags::new()
            .with_affinity(Affinity::Text)
            .jump_if_null()
            .p5(),
        0x52
    );
    let codes: Vec<u8> = [
        Affinity::None,
        Affinity::Blob,
        Affinity::Text,
        Affinity::Numeric,
        Affinity::Integer,
        Affinity::Real,
        Affinity::FlexNum,
    ]
    .iter()
    .map(|a| a.code())
    .collect();
    assert_eq!(codes, b"@ABCDEF");
}

#[test]
fn no_affinity_compares_values_as_they_are() {
    // Numbers sort before text, so 1 != "1" and 1 < "1".
    for flags in [
        CmpFlags::new(),
        CmpFlags::new().with_affinity(Affinity::None),
        CmpFlags::new().with_affinity(Affinity::Blob),
    ] {
        assert_eq!(
            run(Op::Eq, int(1), text("1"), flags),
            (false, int(1), text("1"))
        );
        assert_eq!(run(Op::Lt, int(5), text("1"), flags).0, true);
    }
}

#[test]
fn numeric_affinity_converts_numeric_text() {
    let flags = CmpFlags::new().with_affinity(Affinity::Numeric);
    // "1" is compared as 1. The registers keep their types afterwards (the
    // opcode docs in sqlite3.c still say the conversion is stored back).
    assert_eq!(
        run(Op::Eq, int(1), text("1"), flags),
        (true, int(1), text("1"))
    );
    assert_eq!(run(Op::Gt, int(5), text("10"), flags).0, false);
    // Text that doesn't look like a number stays text.
    assert_eq!(
        run(Op::Eq, int(1), text("abc"), flags),
        (false, int(1), text("abc"))
    );
}

#[test]
fn text_affinity_converts_numbers_to_text() {
    let flags = CmpFlags::new().with_affinity(Affinity::Text);
    assert_eq!(
        run(Op::Eq, int(1), text("1"), flags),
        (true, int(1), text("1"))
    );
    // As text, "5" > "10".
    assert_eq!(run(Op::Gt, int(5), text("10"), flags).0, true);
}

#[test]
fn jump_if_null() {
    for op in [Op::Eq, Op::Ne, Op::Lt, Op::Le, Op::Gt, Op::Ge] {
        assert!(!run(op, Value::Null, int(1), CmpFlags::new()).0, "{op:?}");
        assert!(!run(op, int(1), Value::Null, CmpFlags::new()).0, "{op:?}");
        assert!(
            run(op, Value::Null, int(1), CmpFlags::new().jump_if_null()).0,
            "{op:?}"
        );
        assert!(
            run(op, int(1), Value::Null, CmpFlags::new().jump_if_null()).0,
            "{op:?}"
        );
    }
}

#[test]
fn null_eq() {
    let f = CmpFlags::new().null_eq();
    assert!(run(Op::Eq, Value::Null, Value::Null, f).0);
    assert!(!run(Op::Eq, Value::Null, int(1), f).0);
    assert!(!run(Op::Ne, Value::Null, Value::Null, f).0);
    assert!(run(Op::Ne, Value::Null, int(1), f).0);
    // Without it, NULL = NULL is NULL and the jump is not taken.
    assert!(!run(Op::Eq, Value::Null, Value::Null, CmpFlags::new()).0);
}

#[test]
fn listing_shows_p5() {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let r = b.alloc_register();
    let end = b.make_label();
    b.add(Insn::Lt {
        lhs: r,
        rhs: r,
        target: end,
        flags: CmpFlags::new()
            .with_affinity(Affinity::Numeric)
            .jump_if_null(),
    });
    b.resolve_label(end);
    b.add(Insn::Halt);
    let p = b.finish(0).unwrap();
    let lt = p.instructions().iter().find(|i| i.opcode == "Lt").unwrap();
    assert_eq!(lt.p5, 0x53);
}
