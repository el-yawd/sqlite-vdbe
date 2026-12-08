//! Instructions that need an object in P4 the crate can't supply yet are
//! rejected by `finish` (running them would dereference a NULL pointer), and
//! so are malformed instructions SQLite would read out of bounds.

use sqlite_vdbe::{Affinity, Connection, Error, Insn, KeyInfo};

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
fn unsupported_instructions_are_rejected() {
    let cases = [
        (
            Insn::Compare {
                lhs: 1,
                rhs: 2,
                count: 1,
                flags: 0,
            },
            "Compare",
            "a KeyInfo",
        ),
        (
            Insn::SorterOpen {
                cursor: 0,
                num_columns: 1,
            },
            "SorterOpen",
            "a KeyInfo",
        ),
        (
            Insn::Function {
                const_mask: 0,
                args: 1,
                dest: 2,
            },
            "Function",
            "a function definition (FuncDef)",
        ),
        (
            Insn::AggFinal {
                accum: 1,
                num_args: 1,
            },
            "AggFinal",
            "a function definition (FuncDef)",
        ),
    ];
    for (insn, name, what) in cases {
        match finish_with(insn) {
            Err(Error::Unsupported { insn, needs }) => {
                assert_eq!((insn, needs), (name, what));
            }
            other => panic!("{name}: expected Unsupported, got {:?}", other.err()),
        }
    }
}

#[test]
fn supported_instructions_are_not_rejected() {
    assert!(finish_with(Insn::Integer { value: 1, dest: 1 }).is_ok());
    assert!(
        finish_with(Insn::OpenAutoindex {
            cursor: 0,
            key_info: KeyInfo::new(1),
        })
        .is_ok()
    );
    assert_eq!(Insn::Halt.unsupported(), None);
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
