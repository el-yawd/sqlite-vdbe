//! Property test (ephyra): instructions that need an object SQLite builds
//! internally (a FuncDef or function context, a KeyInfo, an affinity string,
//! an Index, a CollSeq before `min`/`max`) never crash the process: they run,
//! or `finish` rejects them.
//!
//! A segfault can't be caught in-process, so each case runs in a child
//! process: this test binary, re-run with `--exact crash_probe_child` and the
//! case in `SQLITE_VDBE_CRASH_CASE`. If crashes dump core slowly on your
//! system, run with `ulimit -c 0`.

use ephyra::prelude::*;
use sqlite_vdbe::{Affinity, Connection, Cursor, Insn, KeyInfo, Label, Reg};

const CASE_ENV: &str = "SQLITE_VDBE_CRASH_CASE";

/// The instructions under test, by name.
const KINDS: &[&str] = &[
    "Affinity",
    // Move of 0 registers (SQLite's loop would wrap around).
    "MoveZero",
    // An Integer into a register far past this builder's 8.
    "ForeignReg",
    // A cursor this builder never allocated.
    "ForeignCursor",
    // Column past the 1 column of an ephemeral table with a row.
    "ColumnPast",
    // Column on cursor 0, never opened.
    "ColumnUnopened",
    // Column on a sorted sorter.
    "ColumnSorter",
    // OpenDup of a pseudo cursor (not ephemeral).
    "OpenDup",
    // A parameter number outside SQLite's range.
    "Variable",
    "OpenAutoindex",
    "SorterOpen",
    "Compare",
    "ReopenIdx",
    "Function",
    "PureFunc",
    "AggStep",
    "AggFinal",
    "AggValue",
    "AggInverse",
    // On an empty index: the key is missing, so SQLite reads the Index in P4.
    "IdxDelete",
    // SQLite clears the column cache of cursor P3.
    "SorterData",
    // SQLite reads the next instruction (here Halt) as a SeekGE.
    "SeekScan",
];

/// Aggregates with 0, 1 and 2 arguments.
const AGGREGATES: [&str; 3] = ["count", "min", "group_concat"];
/// Aggregates with an inverse and a value function.
const WINDOW_AGGREGATES: [&str; 3] = ["count", "sum", "group_concat"];

/// Registers 1..=8 exist; cursor 0 exists.
#[derive(Clone, Debug, PartialEq)]
struct Case {
    kind: usize,
    regs: [i32; 3],
    count: i32,
}

fn case(g: &mut Source) -> Case {
    Case {
        kind: g.index(KINDS.len()),
        regs: [g.int(1i32..=6), g.int(1i32..=6), g.int(1i32..=6)],
        count: g.int(0i32..=2),
    }
}

fn cases() -> BoxGen<Case> {
    case.boxed()
}

/// The handles a case's numbers name: register `r` is `base + (r - 1)`
/// (`base` is register 1), `c0` is cursor 0 and `c1` cursor 1 (when the
/// kind allocates it), and `top` is a label for an instruction already added.
struct Handles {
    base: Reg,
    c0: Cursor,
    c1: Option<Cursor>,
    top: Label,
}

impl Handles {
    fn reg(&self, r: i32) -> Reg {
        self.base + (r - 1)
    }
}

/// A register (`n` from 1) or cursor (`n` from 0) from another builder.
fn foreign_reg(n: i32) -> Reg {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    b.alloc_registers(n) + (n - 1)
}

fn foreign_cursor(n: i32) -> Cursor {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    (0..=n).map(|_| b.alloc_cursor()).last().unwrap()
}

fn insn(c: &Case, h: &Handles) -> Insn {
    let [a, b, d] = c.regs;
    match KINDS[c.kind] {
        "MoveZero" => {
            return Insn::Move {
                src: h.reg(a),
                dest: h.reg(b),
                count: 0,
            };
        }
        "ForeignReg" => {
            return Insn::Integer {
                value: 7,
                dest: foreign_reg(1000 * a),
            };
        }
        "ForeignCursor" => {
            return Insn::OpenEphemeral {
                cursor: foreign_cursor(1000 * a),
                num_columns: 1,
            };
        }
        _ => {}
    }
    let column = a;
    let (a, b, d) = (h.reg(a), h.reg(b), h.reg(d));
    let n = c.count;
    match KINDS[c.kind] {
        "Variable" => Insn::Variable {
            param: [0, -1, 32767, 40000, 65536][c.regs[0] as usize % 5],
            dest: d,
        },
        "Affinity" => Insn::Affinity {
            start: a,
            affinities: vec![Affinity::Text; n as usize],
        },
        "OpenAutoindex" => Insn::OpenAutoindex {
            cursor: h.c0,
            key_info: KeyInfo::new(n as usize),
        },
        "SorterOpen" => Insn::SorterOpen {
            cursor: h.c0,
            key_info: KeyInfo::new(n as usize),
        },
        "Compare" => Insn::Compare {
            lhs: a,
            rhs: b,
            key_info: KeyInfo::new(n as usize),
        },
        "SeekScan" => Insn::SeekScan {
            steps: n,
            target: h.top,
        },
        // On a sorted sorter at cursor 1, with cursor 0 never opened.
        "SorterData" => Insn::SorterData {
            cursor: h.c1.unwrap(),
            dest: d,
            pseudo_cursor: None,
        },
        // On sqlite_schema (a table b-tree), as an index.
        "ReopenIdx" => Insn::ReopenIdx {
            cursor: h.c0,
            root_page: 1,
            db_num: 0,
            key_info: KeyInfo::new(1).with_extra(1),
        },
        // `max` and `min` read a CollSeq from the instruction before.
        "Function" => Insn::Function {
            name: ["changes", "abs", "max"][n as usize].into(),
            args: a,
            num_args: n,
            dest: d,
        },
        "PureFunc" => Insn::PureFunc {
            name: ["changes", "abs", "max"][n as usize].into(),
            args: a,
            num_args: n,
            dest: d,
        },
        "AggStep" => Insn::AggStep {
            name: AGGREGATES[n as usize].into(),
            args: a,
            num_args: n,
            accum: d,
        },
        "AggFinal" => Insn::AggFinal {
            name: AGGREGATES[n as usize].into(),
            num_args: n,
            accum: d,
        },
        "AggValue" => Insn::AggValue {
            name: WINDOW_AGGREGATES[n as usize].into(),
            num_args: n,
            accum: d,
            dest: b,
        },
        // After an AggStep of the same row (see run_case).
        "AggInverse" => Insn::AggInverse {
            name: WINDOW_AGGREGATES[n as usize].into(),
            args: a,
            num_args: n,
            accum: d,
        },
        "IdxDelete" => Insn::IdxDelete {
            cursor: h.c0,
            key: a,
            num_fields: 1,
        },
        "ColumnPast" | "ColumnUnopened" | "ColumnSorter" => Insn::Column {
            cursor: h.c0,
            column: if KINDS[c.kind] == "ColumnPast" {
                column
            } else {
                0
            },
            dest: d,
        },
        "OpenDup" => Insn::OpenDup {
            cursor: h.c1.unwrap(),
            orig_cursor: h.c0,
        },
        k => unreachable!("{k}"),
    }
}

/// Build and run the case. Unsupported instructions are rejected by `finish`.
fn run_case(c: &Case) {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let base = b.alloc_registers(8);
    let c0 = b.alloc_cursor();
    let mut h = Handles {
        base,
        c0,
        c1: None,
        // Address 1, the first instruction; only SeekScan jumps to it, and
        // `finish` rejects that case (Halt follows, not a SeekGE).
        top: b
            .add(Insn::Integer {
                value: 1,
                dest: base,
            })
            .into(),
    };
    // A one-column record in register 2.
    let record = |b: &mut sqlite_vdbe::ProgramBuilder| {
        b.add(Insn::MakeRecord {
            start: base,
            count: 1,
            dest: base + 1,
            affinities: vec![],
        });
    };
    let end = b.make_label();
    match KINDS[c.kind] {
        "ColumnPast" => {
            b.add(Insn::OpenEphemeral {
                cursor: c0,
                num_columns: 1,
            });
            record(&mut b);
            b.add(Insn::NewRowid {
                cursor: c0,
                dest: base + 2,
                prev_rowid: None,
            });
            b.add(Insn::Insert {
                cursor: c0,
                data: base + 1,
                rowid: base + 2,
            });
            b.add(Insn::Rewind {
                cursor: c0,
                target: end,
            });
        }
        "ColumnSorter" => {
            b.add(Insn::SorterOpen {
                cursor: c0,
                key_info: KeyInfo::new(1),
            });
            record(&mut b);
            b.add(Insn::SorterInsert {
                cursor: c0,
                key: base + 1,
            });
            b.add(Insn::SorterSort {
                cursor: c0,
                target: end,
            });
        }
        "OpenDup" => {
            h.c1 = Some(b.alloc_cursor());
            b.add(Insn::OpenPseudo {
                cursor: c0,
                content: base + 1,
                num_columns: 1,
            });
        }
        _ => {}
    }
    if ["ColumnPast", "ColumnUnopened", "ColumnSorter", "OpenDup"].contains(&KINDS[c.kind]) {
        b.add(insn(c, &h));
        b.resolve_label(end);
        b.add(Insn::Halt);
        if let Ok(mut p) = b.finish(0) {
            let _ = p.step();
        }
        return;
    }
    b.resolve_label(end);
    if KINDS[c.kind] == "SorterData" {
        let sorter = b.alloc_cursor();
        h.c1 = Some(sorter);
        let end = b.make_label();
        b.add(Insn::SorterOpen {
            cursor: sorter,
            key_info: KeyInfo::new(1),
        });
        b.add(Insn::MakeRecord {
            start: base,
            count: 1,
            dest: base + 1,
            affinities: vec![],
        });
        b.add(Insn::SorterInsert {
            cursor: sorter,
            key: base + 1,
        });
        b.add(Insn::SorterSort {
            cursor: sorter,
            target: end,
        });
        b.add(insn(c, &h));
        b.resolve_label(end);
        b.add(Insn::Halt);
        if let Ok(mut p) = b.finish(0) {
            let _ = p.step();
        }
        return;
    }
    if KINDS[c.kind] == "AggInverse" {
        let n = c.count;
        b.add(Insn::AggStep {
            name: WINDOW_AGGREGATES[n as usize].into(),
            args: h.reg(c.regs[0]),
            num_args: n,
            accum: h.reg(c.regs[2]),
        });
    }
    if KINDS[c.kind] == "IdxDelete" {
        b.add(Insn::OpenEphemeralIndex {
            cursor: c0,
            key_info: KeyInfo::new(1),
        });
    }
    b.add(insn(c, &h));
    b.add(Insn::Halt);
    if let Ok(mut p) = b.finish(0) {
        let _ = p.step();
    }
}

/// The child side: runs the case named in the environment, if any.
#[test]
fn crash_probe_child() {
    let Ok(spec) = std::env::var(CASE_ENV) else {
        return;
    };
    let v: Vec<i32> = spec.split(',').map(|x| x.parse().unwrap()).collect();
    run_case(&Case {
        kind: v[0] as usize,
        regs: [v[1], v[2], v[3]],
        count: v[4],
    });
}

#[ephyra::test(gen = cases(), tests = 200)]
fn instructions_needing_sqlite_objects_never_crash(c: Case) {
    let spec = format!(
        "{},{},{},{},{}",
        c.kind, c.regs[0], c.regs[1], c.regs[2], c.count
    );
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "crash_probe_child", "--test-threads=1", "-q"])
        .env(CASE_ENV, &spec)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap();
    // One distinct failure per instruction, so a long run lists them all.
    ephyra::signature(format!("{} crashes", KINDS[c.kind]));
    assert!(
        status.success(),
        "{} crashed the process ({status}); case {spec}",
        KINDS[c.kind]
    );
}
