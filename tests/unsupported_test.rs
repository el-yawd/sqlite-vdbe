//! Instructions that need an object in P4 the crate can't supply yet are
//! rejected by `finish` (running them would dereference a NULL pointer).

use sqlite_vdbe::{Connection, Error, Insn};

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
            Insn::Affinity { start: 1, count: 1 },
            "Affinity",
            "an affinity string",
        ),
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
            num_columns: 1
        })
        .is_ok()
    );
    assert_eq!(Insn::Halt.unsupported(), None);
}
