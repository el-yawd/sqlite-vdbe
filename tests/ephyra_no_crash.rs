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
use sqlite_vdbe::{Affinity, Connection, Insn, KeyInfo};

const CASE_ENV: &str = "SQLITE_VDBE_CRASH_CASE";

/// The instructions under test, by name.
const KINDS: &[&str] = &[
    "Affinity",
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

fn insn(c: &Case) -> Insn {
    let [a, b, d] = c.regs;
    let n = c.count;
    match KINDS[c.kind] {
        "Variable" => Insn::Variable {
            param: [0, -1, 32767, 40000, 65536][a as usize % 5],
            dest: d,
        },
        "Affinity" => Insn::Affinity {
            start: a,
            affinities: vec![Affinity::Text; n as usize],
        },
        "OpenAutoindex" => Insn::OpenAutoindex {
            cursor: 0,
            key_info: KeyInfo::new(n as usize),
        },
        "SorterOpen" => Insn::SorterOpen {
            cursor: 0,
            key_info: KeyInfo::new(n as usize),
        },
        "Compare" => Insn::Compare {
            lhs: a,
            rhs: b,
            key_info: KeyInfo::new(n as usize),
        },
        "SeekScan" => Insn::SeekScan {
            steps: n,
            target: 0,
        },
        // On a sorted sorter at cursor 1, with cursor 0 never opened.
        "SorterData" => Insn::SorterData {
            cursor: 1,
            dest: d,
            pseudo_cursor: None,
        },
        "ReopenIdx" => Insn::ReopenIdx {
            cursor: 0,
            root: 1,
            db_num: 0,
            flags: 0,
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
            cursor: 0,
            key: a,
            num_fields: 1,
        },
        k => unreachable!("{k}"),
    }
}

/// Build and run the case. Unsupported instructions are rejected by `finish`.
fn run_case(c: &Case) {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    b.alloc_registers(8);
    b.alloc_cursor();
    b.add(Insn::Integer { value: 1, dest: 1 });
    if KINDS[c.kind] == "SorterData" {
        let sorter = b.alloc_cursor();
        let end = b.make_label();
        b.add(Insn::SorterOpen {
            cursor: sorter,
            key_info: KeyInfo::new(1),
        });
        b.add(Insn::MakeRecord {
            start: 1,
            count: 1,
            dest: 2,
            affinities: vec![],
        });
        b.add(Insn::SorterInsert {
            cursor: sorter,
            key: 2,
        });
        b.add(Insn::SorterSort {
            cursor: sorter,
            target: end,
        });
        b.add(insn(c));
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
            args: c.regs[0],
            num_args: n,
            accum: c.regs[2],
        });
    }
    if KINDS[c.kind] == "IdxDelete" {
        b.add(Insn::OpenEphemeralIndex {
            cursor: 0,
            key_info: KeyInfo::new(1),
        });
    }
    b.add(insn(c));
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
