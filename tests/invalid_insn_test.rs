//! `finish` rejects instructions SQLite would run out of bounds or with the
//! wrong object: malformed affinity lists, and function instructions that
//! name no function callable that way.

use sqlite_vdbe::{Affinity, Connection, Cursor, Error, Insn, Reg};

/// Builds the instruction from register 1 (the first of four registers).
fn finish_with(insn: impl FnOnce(Reg) -> Insn) -> Result<(), Error> {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let r1 = b.alloc_registers(4);
    b.alloc_cursor();
    b.add(insn(r1));
    b.add(Insn::Halt);
    b.finish(0).map(|_| ())
}

#[test]
fn variable_parameters_outside_sqlites_range_are_rejected() {
    for param in [0, -1, 32767, 40000] {
        match finish_with(|r1| Insn::Variable { param, dest: r1 }) {
            Err(Error::InvalidInsn { insn, reason }) => {
                assert_eq!(
                    (insn, reason),
                    ("Variable", "reads a parameter outside 1..=32766")
                )
            }
            other => panic!("param {param}: got {:?}", other.err()),
        }
    }
    for param in [1, 32766] {
        assert!(
            finish_with(|r1| Insn::Variable { param, dest: r1 }).is_ok(),
            "{param}"
        );
    }
}

/// Register 1 and cursors 0 and 1.
struct Handles {
    r1: Reg,
    c0: Cursor,
    c1: Cursor,
}

fn cursor_error(
    case: impl FnOnce(&Handles) -> (Vec<Insn>, Insn),
) -> Option<(&'static str, &'static str)> {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let r1 = b.alloc_registers(4);
    let c0 = b.alloc_cursor();
    let c1 = b.alloc_cursor();
    let (setup, insn) = case(&Handles { r1, c0, c1 });
    for i in setup {
        b.add(i);
    }
    b.add(insn);
    b.add(Insn::Halt);
    match b.finish(0) {
        Ok(_) => None,
        Err(Error::InvalidInsn { insn, reason }) => Some((insn, reason)),
        Err(e) => panic!("unexpected {e}"),
    }
}

#[test]
fn cursor_misuse_is_rejected() {
    let column = |h: &Handles, column| Insn::Column {
        cursor: h.c0,
        column,
        dest: h.r1,
    };
    let ephemeral = |h: &Handles, num_columns| Insn::OpenEphemeral {
        cursor: h.c0,
        num_columns,
    };
    let past = Some(("Column", "reads past the columns its cursor is opened with"));
    assert_eq!(
        cursor_error(|h| (vec![ephemeral(h, 2)], column(h, 1))),
        None
    );
    assert_eq!(
        cursor_error(|h| (vec![ephemeral(h, 2)], column(h, 2))),
        past
    );
    assert_eq!(
        cursor_error(|h| (vec![ephemeral(h, 2)], column(h, -1))),
        past
    );
    // Reopened with more columns: the most columns count.
    assert_eq!(
        cursor_error(|h| (vec![ephemeral(h, 1), ephemeral(h, 3)], column(h, 2))),
        None
    );
    assert_eq!(
        cursor_error(|h| (vec![], column(h, 0))),
        Some(("Column", "reads from a cursor that is never opened"))
    );
    assert_eq!(
        cursor_error(|h| (
            vec![Insn::SorterOpen {
                cursor: h.c0,
                key_info: sqlite_vdbe::KeyInfo::new(1),
            }],
            column(h, 0)
        )),
        Some((
            "Column",
            "reads from a sorter cursor (read SorterData through OpenPseudo)"
        ))
    );
    let dup = |h: &Handles| Insn::OpenDup {
        cursor: h.c1,
        orig_cursor: h.c0,
    };
    assert_eq!(cursor_error(|h| (vec![ephemeral(h, 1)], dup(h))), None);
    assert_eq!(
        cursor_error(|h| (
            vec![Insn::OpenPseudo {
                cursor: h.c0,
                content: h.r1,
                num_columns: 1
            }],
            dup(h)
        )),
        Some((
            "OpenDup",
            "duplicates a cursor not opened as an ephemeral table or index"
        ))
    );
    // A Column on the duplicate has the original's columns.
    assert_eq!(
        cursor_error(|h| (
            vec![ephemeral(h, 2), dup(h)],
            Insn::Column {
                cursor: h.c1,
                column: 1,
                dest: h.r1
            }
        )),
        None
    );
}

#[test]
fn cursors_opened_by_raw_ops_are_not_checked() {
    let raw_open = Insn::Raw {
        opcode: sqlite_vdbe::RawOpcode::OpenEphemeral,
        p1: 0,
        p2: 1,
        p3: 0,
        p4: sqlite_vdbe::P4::None,
        p5: 0,
    };
    assert_eq!(
        cursor_error(|h| (
            vec![raw_open],
            Insn::Column {
                cursor: h.c0,
                column: 0,
                dest: h.r1
            }
        )),
        None
    );
}

/// Builds an instruction from register 1.
type MakeInsn = fn(Reg) -> Insn;
/// Builds instructions from register 1.
type MakeInsns = fn(Reg) -> Vec<Insn>;

#[test]
fn malformed_instructions_are_rejected() {
    let cases: [(MakeInsn, _, _); 5] = [
        (
            |r1| Insn::Affinity {
                start: r1,
                affinities: vec![],
            },
            "Affinity",
            "needs at least one affinity",
        ),
        (
            |r1| Insn::MakeRecord {
                start: r1,
                count: 1,
                dest: r1 + 2,
                affinities: vec![Affinity::Text, Affinity::Text],
            },
            "MakeRecord",
            "has more affinities than registers",
        ),
        (
            |r1| Insn::AggStep {
                name: "min".into(),
                args: r1,
                num_args: 2,
                accum: r1 + 1,
            },
            "AggStep",
            "uses one of its argument registers as the accumulator",
        ),
        (
            |r1| Insn::Function {
                name: "abs".into(),
                args: r1 + 2,
                num_args: 1,
                dest: r1 + 2,
            },
            "Function",
            "writes its result into one of its argument registers",
        ),
        (
            |r1| Insn::AggValue {
                name: "sum".into(),
                num_args: 1,
                accum: r1 + 1,
                dest: r1 + 1,
            },
            "AggValue",
            "writes its value into the accumulator",
        ),
    ];
    for (insn, name, why) in cases {
        match finish_with(insn) {
            Err(Error::InvalidInsn { insn, reason }) => {
                assert_eq!((insn, reason), (name, why));
            }
            other => panic!("{name}: expected InvalidInsn, got {:?}", other.err()),
        }
    }
}

#[test]
fn well_formed_affinity_instructions_are_accepted() {
    assert!(
        finish_with(|r1| Insn::Affinity {
            start: r1,
            affinities: vec![Affinity::Integer, Affinity::Text],
        })
        .is_ok()
    );
    // A shorter list than `count` is allowed: the rest is used as is.
    assert!(
        finish_with(|r1| Insn::MakeRecord {
            start: r1,
            count: 2,
            dest: r1 + 2,
            affinities: vec![Affinity::Real],
        })
        .is_ok()
    );
}

/// Builds the instructions from register 1 (the first of four registers).
fn function_error(insns: impl FnOnce(Reg) -> Vec<Insn>) -> Option<(String, i32, &'static str)> {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let r1 = b.alloc_registers(4);
    for insn in insns(r1) {
        b.add(insn);
    }
    b.add(Insn::Halt);
    match b.finish(0) {
        Ok(_) => None,
        Err(Error::Function {
            name,
            num_args,
            reason,
        }) => Some((name, num_args, reason)),
        Err(e) => panic!("unexpected error {e}"),
    }
}

/// Reads its arguments from register 1 (`r1`) on, writes register 4.
fn scalar(r1: Reg, name: &str, num_args: i32) -> Insn {
    Insn::Function {
        name: name.into(),
        args: r1,
        num_args,
        dest: r1 + 3,
    }
}

/// Reads its arguments from register 1 (`r1`) on, into register 3.
fn step(r1: Reg, name: &str, num_args: i32) -> Insn {
    Insn::AggStep {
        name: name.into(),
        args: r1,
        num_args,
        accum: r1 + 2,
    }
}

#[test]
fn function_instructions_that_name_no_callable_function_are_rejected() {
    let cases: [(MakeInsns, _); 8] = [
        (
            |r1| vec![scalar(r1, "no_such_function", 1)],
            "no such function",
        ),
        // abs takes one argument.
        (|r1| vec![scalar(r1, "abs", 2)], "no such function"),
        (
            |r1| vec![scalar(r1, "coalesce", 2)],
            "is part of SQL syntax, not callable",
        ),
        (|r1| vec![scalar(r1, "sum", 1)], "is an aggregate"),
        (|r1| vec![step(r1, "abs", 1)], "is not an aggregate"),
        (
            |r1| vec![step(r1, "row_number", 0)],
            "is a window-only function",
        ),
        (
            |r1| {
                vec![Insn::AggInverse {
                    name: "min".into(),
                    args: r1,
                    num_args: 1,
                    accum: r1 + 2,
                }]
            },
            "has no inverse (not usable as a window function)",
        ),
        (
            |r1| vec![step(r1, "sum", 1), step(r1, "count", 1)],
            "uses the accumulator register of another aggregate",
        ),
    ];
    for (i, (insns, reason)) in cases.into_iter().enumerate() {
        let got = function_error(insns).map(|(_, _, r)| r);
        assert_eq!(got, Some(reason), "case {i}");
    }
}

#[test]
fn callable_functions_are_accepted() {
    assert_eq!(function_error(|r1| vec![scalar(r1, "ABS", 1)]), None);
    assert_eq!(function_error(|r1| vec![scalar(r1, "max", 3)]), None);
    // The same aggregate may step one accumulator many times.
    assert_eq!(
        function_error(|r1| vec![
            step(r1, "sum", 1),
            step(r1, "SUM", 1),
            Insn::AggFinal {
                name: "sum".into(),
                num_args: 1,
                accum: r1 + 2
            },
        ]),
        None
    );
}

fn seek_scan_error(open_index: bool, then_seek: bool) -> Option<Error> {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let key = b.alloc_register();
    let cursor = b.alloc_cursor();
    b.add(if open_index {
        Insn::OpenEphemeralIndex {
            cursor,
            key_info: sqlite_vdbe::KeyInfo::new(1),
        }
    } else {
        Insn::OpenEphemeral {
            cursor,
            num_columns: 1,
        }
    });
    let (found, miss) = (b.make_label(), b.make_label());
    b.add(Insn::SeekScan {
        steps: 1,
        target: found,
    });
    if then_seek {
        b.add(Insn::SeekGE {
            cursor,
            target: miss,
            key,
            num_fields: 1,
        });
    }
    b.resolve_label(found);
    b.resolve_label(miss);
    b.add(Insn::Halt);
    b.finish(0).err()
}

#[test]
fn seek_scan_needs_a_seek_ge_on_an_index_cursor_next() {
    assert!(seek_scan_error(true, true).is_none());
    for (index, seek) in [(true, false), (false, true)] {
        match seek_scan_error(index, seek) {
            Some(Error::InvalidInsn { insn, reason }) => assert_eq!(
                (insn, reason),
                (
                    "SeekScan",
                    "must be followed by a SeekGE on an index cursor"
                )
            ),
            other => panic!("index={index} seek={seek}: got {other:?}"),
        }
    }
}

#[test]
fn a_second_init_is_rejected() {
    // Every program starts with an Init; SQLite resolves labels only after
    // the last one, so a second Init would leave earlier labels unresolved.
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let start = b.make_label();
    b.add(Insn::Goto { target: start });
    b.resolve_label(start);
    let here = b.label_here();
    b.add(Insn::Init { target: here });
    b.add(Insn::Halt);
    match b.finish(0) {
        Err(Error::InvalidInsn { insn: "Init", .. }) => {}
        other => panic!("expected InvalidInsn for Init, got {:?}", other.err()),
    }
}

#[test]
fn handles_the_builder_did_not_allocate_are_rejected() {
    // A register and a cursor from another builder, past this one's.
    let mut other_conn = Connection::open_in_memory().unwrap();
    let mut other = other_conn.new_program().unwrap();
    let far_reg = other.alloc_registers(10) + 9;
    let far_cursor = (0..3).map(|_| other.alloc_cursor()).last().unwrap();

    let mut conn = Connection::open_in_memory().unwrap();
    let mut reasons = |build: &dyn Fn(&mut sqlite_vdbe::ProgramBuilder)| {
        let mut b = conn.new_program().unwrap();
        build(&mut b);
        b.add(Insn::Halt);
        match b.finish(0) {
            Ok(_) => None,
            Err(Error::InvalidInsn { insn, reason }) => Some((insn, reason)),
            Err(e) => panic!("unexpected {e}"),
        }
    };
    let reg = Some(("Integer", "uses a register this builder did not allocate"));
    assert_eq!(
        reasons(&|b| {
            b.alloc_registers(2);
            b.add(Insn::Integer {
                value: 1,
                dest: far_reg,
            });
        }),
        reg
    );
    // A run past the end of the allocation.
    assert_eq!(
        reasons(&|b| {
            let r = b.alloc_registers(2);
            b.add(Insn::ResultRow { start: r, count: 3 });
        }),
        Some(("ResultRow", "uses a register this builder did not allocate"))
    );
    assert_eq!(
        reasons(&|b| {
            let r = b.alloc_registers(3);
            b.add(Insn::ResultRow { start: r, count: 3 });
        }),
        None
    );
    // Registers allocated after the instruction count.
    assert_eq!(
        reasons(&|b| {
            let r = b.alloc_register();
            b.add(Insn::ResultRow { start: r, count: 2 });
            b.alloc_register();
        }),
        None
    );
    assert_eq!(
        reasons(&|b| {
            b.alloc_cursor();
            b.add(Insn::OpenEphemeral {
                cursor: far_cursor,
                num_columns: 1,
            });
        }),
        Some((
            "OpenEphemeral",
            "uses a cursor this builder did not allocate"
        ))
    );
}

#[test]
fn copy_and_move_misuse_is_rejected() {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut check = |make: &dyn Fn(sqlite_vdbe::Reg) -> Insn| {
        let mut b = conn.new_program().unwrap();
        let r = b.alloc_registers(6);
        b.add(make(r));
        b.add(Insn::Halt);
        match b.finish(0) {
            Ok(_) => None,
            Err(Error::InvalidInsn { reason, .. }) => Some(reason),
            Err(e) => panic!("unexpected {e}"),
        }
    };
    assert_eq!(
        check(&|r| Insn::Copy {
            src: r,
            dest: r + 3,
            count: 0
        }),
        Some("has a count below 1")
    );
    assert_eq!(
        check(&|r| Insn::Move {
            src: r,
            dest: r + 3,
            count: 0
        }),
        Some("has a count below 1")
    );
    assert_eq!(
        check(&|r| Insn::Copy {
            src: r,
            dest: r,
            count: 2
        }),
        Some("copies registers onto themselves")
    );
    assert_eq!(
        check(&|r| Insn::Move {
            src: r,
            dest: r + 1,
            count: 2
        }),
        Some("moves between overlapping register ranges")
    );
    // Overlapping Copy is allowed (one register at a time, from the first).
    assert_eq!(
        check(&|r| Insn::Copy {
            src: r,
            dest: r + 1,
            count: 2
        }),
        None
    );
    assert_eq!(
        check(&|r| Insn::Move {
            src: r,
            dest: r + 2,
            count: 2
        }),
        None
    );
}

#[test]
fn is_type_on_a_cursor_never_opened_is_rejected() {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let cursor = b.alloc_cursor();
    let target = b.make_label();
    b.add(Insn::IsType {
        cursor,
        target,
        column: 0,
        type_mask: 0x10,
    });
    b.resolve_label(target);
    b.add(Insn::Halt);
    match b.finish(0) {
        Err(Error::InvalidInsn { insn, reason }) => assert_eq!(
            (insn, reason),
            ("Column", "reads from a cursor that is never opened")
        ),
        other => panic!("expected InvalidInsn, got {:?}", other.err()),
    }
}
