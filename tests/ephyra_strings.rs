//! Property tests (ephyra): any string loaded with `String` or `String8`, and
//! any blob loaded with `Blob`, reads back exactly, including NUL bytes and
//! non-ASCII text.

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

fn blobs() -> BoxGen<Vec<u8>> {
    gens::frequency(vec![
        (
            1,
            gens::pick_from(vec![vec![], vec![0], vec![0, 0, 0], vec![0xff, 0, 0x41]]).boxed(),
        ),
        (3, gens::vec(gens::int(0u8..=255)).len(0..=64).boxed()),
    ])
    .boxed()
}

#[ephyra::test(gen = blobs(), tests = 3000)]
fn blobs_load_exactly(v: Vec<u8>) {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let r = b.alloc_register();
    b.add(Insn::Blob {
        value: v.clone(),
        dest: r,
    });
    b.add(Insn::ResultRow { start: r, count: 1 });
    b.add(Insn::Halt);
    let mut p = b.finish(1).unwrap();
    assert_eq!(p.step().unwrap(), StepResult::Row);
    assert_eq!(p.column_value(0), Value::Blob(v));
}
