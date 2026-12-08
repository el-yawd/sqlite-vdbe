//! Property test (ephyra): any string loaded with `String` or `String8`
//! reads back exactly, including NUL bytes and non-ASCII text.

use ephyra::gens;
use ephyra::prelude::*;
use sqlite_vdbe::{Connection, Insn, StepResult, Value};

fn strings() -> BoxGen<String> {
    gens::frequency(vec![
        (
            2,
            gens::pick_from(
                [
                    "",
                    "\0",
                    "a\0b",
                    "\0\0",
                    "é",
                    "\u{10FFFF}",
                    "trailing\0",
                    "x",
                ]
                .iter()
                .map(|s| s.to_string())
                .collect(),
            )
            .boxed(),
        ),
        (3, gens::string_len(gens::char(), 0..=24).boxed()),
    ])
    .boxed()
}

#[ephyra::test(tests = 3000)]
fn strings_load_exactly(#[ephyra(gen = strings())] s: String, with_string8: bool) {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let r = b.alloc_register();
    b.add(if with_string8 {
        Insn::String8 {
            value: s.clone(),
            dest: r,
        }
    } else {
        Insn::String {
            value: s.clone(),
            dest: r,
        }
    });
    b.add(Insn::ResultRow { start: r, count: 1 });
    b.add(Insn::Halt);
    let mut p = b.finish(1).unwrap();
    assert_eq!(p.step().unwrap(), StepResult::Row);
    assert_eq!(p.column_value(0), Value::Text(s));
}
