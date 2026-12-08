//! Sort rows with a sorter, case-insensitively and descending.
//!
//! Equivalent to `SELECT word FROM (VALUES ...) ORDER BY word COLLATE NOCASE
//! DESC`: insert each word into a sorter ordered by a `KeyInfo`, then read
//! them back in order through a pseudo-table cursor.

use sqlite_vdbe::{Collation, Connection, Insn, KeyInfo, StepResult};

fn main() -> sqlite_vdbe::Result<()> {
    let words = ["banana", "Apple", "cherry", "apricot", "Blueberry"];

    let mut conn = Connection::open_in_memory()?;
    let mut b = conn.new_program()?;
    let sorter = b.alloc_cursor();
    let reader = b.alloc_cursor();
    let word = b.alloc_register();
    let record = b.alloc_register();

    // One key field: NOCASE, descending.
    b.add(Insn::SorterOpen {
        cursor: sorter,
        key_info: KeyInfo::new(1).collation(0, Collation::NoCase).desc(0),
    });
    for w in words {
        b.add(Insn::String8 {
            value: w.into(),
            dest: word,
        });
        b.add(Insn::MakeRecord {
            start: word,
            count: 1,
            dest: record,
            affinities: vec![],
        });
        b.add(Insn::SorterInsert {
            cursor: sorter,
            key: record,
        });
    }

    // Read the sorted records through a pseudo-table over `record`.
    b.add(Insn::OpenPseudo {
        cursor: reader,
        content: record,
        num_columns: 1,
    });
    let done = b.make_label();
    b.add(Insn::SorterSort {
        cursor: sorter,
        target: done,
    });
    let top = b.label_here();
    b.add(Insn::SorterData {
        cursor: sorter,
        dest: record,
        pseudo_cursor: Some(reader),
    });
    b.add(Insn::Column {
        cursor: reader,
        column: 0,
        dest: word,
    });
    b.add(Insn::ResultRow {
        start: word,
        count: 1,
    });
    b.add(Insn::SorterNext {
        cursor: sorter,
        target: top,
    });
    b.resolve_label(done);
    b.add(Insn::Halt);

    let mut program = b.finish(1)?;
    while program.step()? == StepResult::Row {
        println!("{}", program.column_text(0).unwrap_or_default());
    }
    Ok(())
}
