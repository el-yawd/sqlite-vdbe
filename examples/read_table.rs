//! Read a table created with SQL, and aggregate it in a built program.
//!
//! Equivalent to `SELECT name, qty FROM items; SELECT sum(qty) FROM items;`
//! in one program: scan the table with a cursor, return each row, and sum
//! the quantities with the `sum` aggregate.

use sqlite_vdbe::{Connection, Insn, StepResult, Value};

fn main() -> sqlite_vdbe::Result<()> {
    let mut conn = Connection::open_in_memory()?;

    // Set up with ordinary SQL.
    for sql in [
        "CREATE TABLE items(name TEXT, qty INTEGER)",
        "INSERT INTO items VALUES ('apples', 3), ('pears', 5), ('figs', 2)",
    ] {
        conn.prepare(sql)?.step()?;
    }
    let mut root = conn.prepare("SELECT rootpage FROM sqlite_schema WHERE name = 'items'")?;
    root.step()?;
    let root_page = root.column_int(0);
    drop(root);

    let mut b = conn.new_program()?;
    let items = b.alloc_cursor();
    let row = b.alloc_registers(2); // name, qty
    let total = b.alloc_register();

    b.add(Insn::Transaction {
        db_num: 0,
        write: 0,
    });
    b.add(Insn::OpenRead {
        cursor: items,
        root_page,
        db_num: 0,
        num_columns: 2,
    });

    let done = b.make_label();
    b.add(Insn::Rewind {
        cursor: items,
        target: done,
    });
    let top = b.label_here();
    for column in 0..2 {
        b.add(Insn::Column {
            cursor: items,
            column,
            dest: row + column,
        });
    }
    b.add(Insn::ResultRow {
        start: row,
        count: 2,
    });
    b.add(Insn::AggStep {
        name: "sum".into(),
        args: row + 1,
        num_args: 1,
        accum: total,
    });
    b.add(Insn::Next {
        cursor: items,
        target: top,
    });
    b.resolve_label(done);

    b.add(Insn::AggFinal {
        name: "sum".into(),
        num_args: 1,
        accum: total,
    });
    b.add(Insn::Null {
        dest: row,
        count: 1,
    });
    b.add(Insn::Copy {
        src: total,
        dest: row + 1,
        count: 1,
    });
    b.add(Insn::ResultRow {
        start: row,
        count: 2,
    });
    b.add(Insn::Halt);

    let mut program = b.finish(2)?;
    println!("{program}");
    while program.step()? == StepResult::Row {
        match program.column_value(0) {
            Value::Null => println!("total: {}", program.column_int64(1)),
            name => println!("{name:?}: {}", program.column_int64(1)),
        }
    }
    Ok(())
}
