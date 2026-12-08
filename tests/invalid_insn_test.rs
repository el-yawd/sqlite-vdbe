//! `finish` rejects instructions SQLite would run out of bounds or with the
//! wrong object: malformed affinity lists, and function instructions that
//! name no function callable that way.

use sqlite_vdbe::{Affinity, Connection, Error, Insn};

fn finish_with(insn: Insn) -> Result<(), Error> {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    b.alloc_registers(4);
    b.alloc_cursor();
    b.add(insn);
    b.add(Insn::Halt);
    b.finish(0).map(|_| ())
}

#[test]
fn variable_parameters_outside_sqlites_range_are_rejected() {
    for param in [0, -1, 32767, 40000] {
        match finish_with(Insn::Variable { param, dest: 1 }) {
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
            finish_with(Insn::Variable { param, dest: 1 }).is_ok(),
            "{param}"
        );
    }
}

fn cursor_error(setup: Vec<Insn>, insn: Insn) -> Option<(&'static str, &'static str)> {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    b.alloc_registers(4);
    b.alloc_cursor();
    b.alloc_cursor();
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
    let column = |column| Insn::Column {
        cursor: 0,
        column,
        dest: 1,
    };
    let ephemeral = |num_columns| Insn::OpenEphemeral {
        cursor: 0,
        num_columns,
    };
    let past = Some(("Column", "reads past the columns its cursor is opened with"));
    assert_eq!(cursor_error(vec![ephemeral(2)], column(1)), None);
    assert_eq!(cursor_error(vec![ephemeral(2)], column(2)), past);
    assert_eq!(cursor_error(vec![ephemeral(2)], column(-1)), past);
    // Reopened with more columns: the most columns count.
    assert_eq!(
        cursor_error(vec![ephemeral(1), ephemeral(3)], column(2)),
        None
    );
    assert_eq!(
        cursor_error(vec![], column(0)),
        Some(("Column", "reads from a cursor that is never opened"))
    );
    assert_eq!(
        cursor_error(
            vec![Insn::SorterOpen {
                cursor: 0,
                key_info: sqlite_vdbe::KeyInfo::new(1),
            }],
            column(0)
        ),
        Some((
            "Column",
            "reads from a sorter cursor (read SorterData through OpenPseudo)"
        ))
    );
    let dup = Insn::OpenDup {
        cursor: 1,
        orig_cursor: 0,
    };
    assert_eq!(cursor_error(vec![ephemeral(1)], dup.clone()), None);
    assert_eq!(
        cursor_error(
            vec![Insn::OpenPseudo {
                cursor: 0,
                content: 1,
                num_columns: 1
            }],
            dup.clone()
        ),
        Some((
            "OpenDup",
            "duplicates a cursor not opened as an ephemeral table or index"
        ))
    );
    // A Column on the duplicate has the original's columns.
    assert_eq!(
        cursor_error(
            vec![ephemeral(2), dup],
            Insn::Column {
                cursor: 1,
                column: 1,
                dest: 1
            }
        ),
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
        cursor_error(
            vec![raw_open],
            Insn::Column {
                cursor: 0,
                column: 0,
                dest: 1
            }
        ),
        None
    );
}

#[test]
fn malformed_instructions_are_rejected() {
    let cases = [
        (
            Insn::Affinity {
                start: 1,
                affinities: vec![],
            },
            "Affinity",
            "needs at least one affinity",
        ),
        (
            Insn::MakeRecord {
                start: 1,
                count: 1,
                dest: 3,
                affinities: vec![Affinity::Text, Affinity::Text],
            },
            "MakeRecord",
            "has more affinities than registers",
        ),
        (
            Insn::AggStep {
                name: "min".into(),
                args: 1,
                num_args: 2,
                accum: 2,
            },
            "AggStep",
            "uses one of its argument registers as the accumulator",
        ),
        (
            Insn::Function {
                name: "abs".into(),
                args: 3,
                num_args: 1,
                dest: 3,
            },
            "Function",
            "writes its result into one of its argument registers",
        ),
        (
            Insn::AggValue {
                name: "sum".into(),
                num_args: 1,
                accum: 2,
                dest: 2,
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
        finish_with(Insn::Affinity {
            start: 1,
            affinities: vec![Affinity::Integer, Affinity::Text],
        })
        .is_ok()
    );
    // A shorter list than `count` is allowed: the rest is used as is.
    assert!(
        finish_with(Insn::MakeRecord {
            start: 1,
            count: 2,
            dest: 3,
            affinities: vec![Affinity::Real],
        })
        .is_ok()
    );
}

fn function_error(insns: Vec<Insn>) -> Option<(String, i32, &'static str)> {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    b.alloc_registers(4);
    for insn in insns {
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

fn scalar(name: &str, num_args: i32) -> Insn {
    Insn::Function {
        name: name.into(),
        args: 1,
        num_args,
        dest: 4,
    }
}

fn step(name: &str, num_args: i32, accum: i32) -> Insn {
    Insn::AggStep {
        name: name.into(),
        args: 1,
        num_args,
        accum,
    }
}

#[test]
fn function_instructions_that_name_no_callable_function_are_rejected() {
    let cases = [
        (vec![scalar("no_such_function", 1)], "no such function"),
        // abs takes one argument.
        (vec![scalar("abs", 2)], "no such function"),
        (
            vec![scalar("coalesce", 2)],
            "is part of SQL syntax, not callable",
        ),
        (vec![scalar("sum", 1)], "is an aggregate"),
        (vec![step("abs", 1, 3)], "is not an aggregate"),
        (vec![step("row_number", 0, 3)], "is a window-only function"),
        (
            vec![Insn::AggInverse {
                name: "min".into(),
                args: 1,
                num_args: 1,
                accum: 3,
            }],
            "has no inverse (not usable as a window function)",
        ),
        (
            vec![step("sum", 1, 3), step("count", 1, 3)],
            "uses the accumulator register of another aggregate",
        ),
    ];
    for (insns, reason) in cases {
        let what = format!("{insns:?}");
        let got = function_error(insns).map(|(_, _, r)| r);
        assert_eq!(got, Some(reason), "{what}");
    }
}

#[test]
fn callable_functions_are_accepted() {
    assert_eq!(function_error(vec![scalar("ABS", 1)]), None);
    assert_eq!(function_error(vec![scalar("max", 3)]), None);
    // The same aggregate may step one accumulator many times.
    assert_eq!(
        function_error(vec![
            step("sum", 1, 3),
            step("SUM", 1, 3),
            Insn::AggFinal {
                name: "sum".into(),
                num_args: 1,
                accum: 3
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
