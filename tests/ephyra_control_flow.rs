//! Property test (ephyra): programs made of jumps, labels, subroutines and
//! register operations print the same rows as a small interpreter of the same
//! program, and their listing shows each instruction at its address with
//! every jump resolved to the right one.
//!
//! Jumps only go forward and subroutines don't call each other, so every
//! program terminates. Programs are sometimes hundreds of instructions long,
//! past the point where SQLite grows its opcode array.

use ephyra::prelude::*;
use sqlite_vdbe::{Connection, Insn, Label, Reg, StepResult};

/// Register 0 is the counter used by `IfPos` (always an integer); 1..=3 hold
/// data (an integer or NULL).
const DATA: [usize; 3] = [1, 2, 3];

#[derive(Clone, Debug, PartialEq)]
enum Op {
    Set(usize, i64),
    Null(usize),
    Copy(usize, usize),
    AddImm(usize, i32),
    Emit(usize),
    If(usize, bool, usize),
    IfNot(usize, bool, usize),
    IsNull(usize, usize),
    NotNull(usize, usize),
    Goto(usize),
    /// `IfPos` on the counter, with this decrement.
    CountDown(i32, usize),
    /// `Gosub` to subroutine N.
    Call(usize),
    /// Run subroutine N in line: emit the counter (so a wrong jump back shows
    /// up as extra rows instead of a silent loop), `BeginSubrtn` (sets the
    /// return register to NULL), its body, then `Return`, which falls through
    /// because the register holds no address.
    Inline(usize),
}

impl Op {
    fn target(&self) -> Option<usize> {
        match self {
            Op::If(_, _, t)
            | Op::IfNot(_, _, t)
            | Op::IsNull(_, t)
            | Op::NotNull(_, t)
            | Op::Goto(t)
            | Op::CountDown(_, t) => Some(*t),
            _ => None,
        }
    }

    fn target_mut(&mut self) -> Option<&mut usize> {
        match self {
            Op::If(_, _, t)
            | Op::IfNot(_, _, t)
            | Op::IsNull(_, t)
            | Op::NotNull(_, t)
            | Op::Goto(t)
            | Op::CountDown(_, t) => Some(t),
            _ => None,
        }
    }

    fn opcode(&self) -> &'static str {
        match self {
            Op::Set(..) => "Int64",
            Op::Null(..) => "Null",
            Op::Copy(..) => "Copy",
            Op::AddImm(..) => "AddImm",
            Op::Emit(..) => "ResultRow",
            Op::If(..) => "If",
            Op::IfNot(..) => "IfNot",
            Op::IsNull(..) => "IsNull",
            Op::NotNull(..) => "NotNull",
            Op::Goto(..) => "Goto",
            Op::CountDown(..) => "IfPos",
            Op::Call(..) => "Gosub",
            Op::Inline(..) => "ResultRow",
        }
    }
}

/// `main` jumps only forward, to a position in `1..=main.len()` past the
/// jump (`main.len()` is the final `Halt`). Subroutines are straight-line.
#[derive(Clone, Debug, PartialEq)]
struct Prog {
    counter: i64,
    main: Vec<Op>,
    subs: Vec<Vec<Op>>,
}

// ---------------------------------------------------------------------------
// Generator and shrinker
// ---------------------------------------------------------------------------

fn value(g: &mut Source) -> i64 {
    match g.int(0u8..=3) {
        0 => g.int(-3i64..=3),
        1 => *g.pick(&[0, 1, -1, i64::MAX, i64::MIN]),
        _ => g.int(-1000i64..=1000),
    }
}

fn straight_op(g: &mut Source) -> Op {
    let r = DATA[g.index(DATA.len())];
    match g.int(0u8..=4) {
        0 => Op::Set(r, value(g)),
        1 => Op::Null(r),
        // To another register (Copy onto itself is rejected by `finish`).
        2 => {
            let others: Vec<usize> = DATA.iter().copied().filter(|&d| d != r).collect();
            Op::Copy(r, others[g.index(others.len())])
        }
        3 => Op::AddImm(r, *g.pick(&[0, 1, -1, 7, i32::MAX, i32::MIN])),
        _ => Op::Emit(r),
    }
}

fn prog(g: &mut Source) -> Prog {
    let n_subs = g.int(0usize..=3);
    let subs: Vec<Vec<Op>> = (0..n_subs)
        .map(|_| {
            let len = g.int(0usize..=6);
            (0..len).map(|_| straight_op(g)).collect()
        })
        .collect();
    let len = if g.bool_with(0.1) {
        g.int(100usize..=400)
    } else {
        g.int(0usize..=40)
    };
    let mut main = Vec::with_capacity(len);
    for i in 0..len {
        let r = DATA[g.index(DATA.len())];
        let t = g.int(i + 1..=len);
        let op = match g.int(0u8..=9) {
            0 => Op::If(r, g.bool(), t),
            1 => Op::IfNot(r, g.bool(), t),
            2 => Op::IsNull(r, t),
            3 => Op::NotNull(r, t),
            4 => Op::Goto(t),
            5 => Op::CountDown(g.int(1i32..=3), t),
            6 if n_subs > 0 => Op::Call(g.index(n_subs)),
            7 if n_subs > 0 => Op::Inline(g.index(n_subs)),
            _ => straight_op(g),
        };
        main.push(op);
    }
    Prog {
        counter: g.int(-2i64..=6),
        main,
        subs,
    }
}

/// Remove main op `i`, keeping every jump forward and in range.
fn remove_main(p: &Prog, i: usize) -> Prog {
    let mut q = p.clone();
    q.main.remove(i);
    for op in q.main.iter_mut() {
        if let Some(t) = op.target_mut()
            && *t > i
        {
            *t -= 1;
        }
    }
    q
}

#[ephyra::shrinker]
fn shrink_prog(p: &Prog) -> Vec<Prog> {
    let mut out = Vec::new();
    for i in (0..p.main.len()).rev() {
        out.push(remove_main(p, i));
    }
    for s in 0..p.subs.len() {
        for i in 0..p.subs[s].len() {
            let mut q = p.clone();
            q.subs[s].remove(i);
            out.push(q);
        }
    }
    out
}

fn progs() -> BoxGen<Prog> {
    prog.with_shrink(shrink_prog).boxed()
}

// ---------------------------------------------------------------------------
// Model
// ---------------------------------------------------------------------------

fn interpret(p: &Prog) -> Vec<Option<i64>> {
    let mut counter = p.counter;
    let mut regs: [Option<i64>; 4] = [None; 4];
    let mut out = Vec::new();
    let straight = |op: &Op, regs: &mut [Option<i64>; 4], out: &mut Vec<Option<i64>>| match op {
        Op::Set(r, v) => regs[*r] = Some(*v),
        Op::Null(r) => regs[*r] = None,
        Op::Copy(s, d) => regs[*d] = regs[*s],
        // AddImm makes the value an integer first (NULL is 0), then wraps.
        Op::AddImm(r, k) => regs[*r] = Some(regs[*r].unwrap_or(0).wrapping_add(*k as i64)),
        Op::Emit(r) => out.push(regs[*r]),
        _ => unreachable!(),
    };
    let mut pc = 0;
    while pc < p.main.len() {
        let op = &p.main[pc];
        let jump = match op {
            // A value is true if it is non-zero; NULL jumps only if asked to.
            Op::If(r, jin, _) => regs[*r].map_or(*jin, |v| v != 0),
            Op::IfNot(r, jin, _) => regs[*r].map_or(*jin, |v| v == 0),
            Op::IsNull(r, _) => regs[*r].is_none(),
            Op::NotNull(r, _) => regs[*r].is_some(),
            Op::Goto(_) => true,
            Op::CountDown(dec, _) => {
                if counter > 0 {
                    counter -= *dec as i64;
                    true
                } else {
                    false
                }
            }
            Op::Call(s) => {
                for sop in &p.subs[*s] {
                    straight(sop, &mut regs, &mut out);
                }
                false
            }
            Op::Inline(s) => {
                out.push(Some(counter));
                for sop in &p.subs[*s] {
                    straight(sop, &mut regs, &mut out);
                }
                false
            }
            _ => {
                straight(op, &mut regs, &mut out);
                false
            }
        };
        pc = if jump { op.target().unwrap() } else { pc + 1 };
    }
    out
}

// ---------------------------------------------------------------------------
// Property
// ---------------------------------------------------------------------------

#[ephyra::test(gen = progs(), tests = 2000)]
fn programs_match_model(p: Prog) {
    let mut conn = Connection::open_in_memory().unwrap();
    let mut b = conn.new_program().unwrap();
    let regs: Vec<Reg> = (0..4).map(|_| b.alloc_register()).collect();
    let rets: Vec<Reg> = p.subs.iter().map(|_| b.alloc_register()).collect();
    let pos: Vec<Label> = (0..=p.main.len()).map(|_| b.make_label()).collect();
    let subs: Vec<Label> = p.subs.iter().map(|_| b.make_label()).collect();

    let straight = |b: &mut sqlite_vdbe::ProgramBuilder, op: &Op| {
        b.add(match op {
            Op::Set(r, v) => Insn::Int64 {
                value: *v,
                dest: regs[*r],
            },
            Op::Null(r) => Insn::Null {
                dest: regs[*r],
                count: 0,
            },
            Op::Copy(s, d) => Insn::Copy {
                src: regs[*s],
                dest: regs[*d],
                count: 1,
            },
            Op::AddImm(r, k) => Insn::AddImm {
                dest: regs[*r],
                value: *k,
            },
            Op::Emit(r) => Insn::ResultRow {
                start: regs[*r],
                count: 1,
            },
            _ => unreachable!(),
        });
    };

    // SQLite leaves registers undefined (not NULL) until written, so set the
    // data registers to NULL first. Each main op is then one instruction.
    b.add(Insn::Int64 {
        value: p.counter,
        dest: regs[0],
    });
    b.add(Insn::Null {
        dest: regs[1],
        count: 3,
    });
    let first = 3; // after Init, the counter's Int64 and the Null
    // Address of each main position: every op is one instruction, except
    // Inline (ResultRow, BeginSubrtn, the body, Return).
    let size = |op: &Op| match op {
        Op::Inline(s) => 3 + p.subs[*s].len(),
        _ => 1,
    };
    let mut at = vec![first];
    for op in &p.main {
        at.push(at.last().unwrap() + size(op));
    }
    for (i, op) in p.main.iter().enumerate() {
        b.resolve_label(pos[i]);
        match op {
            Op::If(r, jin, t) => b.add(Insn::If {
                src: regs[*r],
                target: pos[*t],
                jump_if_null: *jin,
            }),
            Op::IfNot(r, jin, t) => b.add(Insn::IfNot {
                src: regs[*r],
                target: pos[*t],
                jump_if_null: *jin,
            }),
            Op::IsNull(r, t) => b.add(Insn::IsNull {
                src: regs[*r],
                target: pos[*t],
            }),
            Op::NotNull(r, t) => b.add(Insn::NotNull {
                src: regs[*r],
                target: pos[*t],
            }),
            Op::Goto(t) => b.add(Insn::Goto { target: pos[*t] }),
            Op::CountDown(dec, t) => b.add(Insn::IfPos {
                src: regs[0],
                target: pos[*t],
                decrement: *dec,
            }),
            Op::Call(s) => b.add(Insn::Gosub {
                return_reg: rets[*s],
                target: subs[*s],
            }),
            Op::Inline(s) => {
                b.add(Insn::ResultRow {
                    start: regs[0],
                    count: 1,
                });
                b.add(Insn::BeginSubrtn {
                    return_reg: rets[*s],
                });
                for sop in &p.subs[*s] {
                    straight(&mut b, sop);
                }
                b.add(Insn::Return {
                    return_reg: rets[*s],
                })
            }
            _ => {
                straight(&mut b, op);
                continue;
            }
        };
    }
    b.resolve_label(pos[p.main.len()]);
    b.add(Insn::Halt);
    let mut sub_addr = Vec::new();
    let mut addr = at[p.main.len()] + 1;
    for (s, body) in p.subs.iter().enumerate() {
        sub_addr.push(addr);
        b.resolve_label(subs[s]);
        for op in body {
            straight(&mut b, op);
        }
        b.add(Insn::Return {
            return_reg: rets[s],
        });
        addr += body.len() + 1;
    }
    let mut prog = b.finish(1).unwrap();

    // The listing: one entry per instruction, jumps resolved.
    let ins = prog.instructions();
    // After the program, `finish` may add a setup block that sets the
    // registers to NULL (Null, Goto); nothing else.
    let tail: Vec<&str> = ins[addr.min(ins.len())..]
        .iter()
        .map(|i| i.opcode.as_str())
        .collect();
    assert!(
        ins.len() >= addr && (tail.is_empty() || tail == ["Null", "Goto"]),
        "listing length {} for {addr} instructions, tail {tail:?}",
        ins.len()
    );
    assert_eq!(ins[0].opcode, "Init");
    for (i, op) in p.main.iter().enumerate() {
        let insn = &ins[at[i]];
        assert_eq!(insn.opcode, op.opcode(), "opcode at {}", at[i]);
        if let Some(t) = op.target() {
            assert_eq!(insn.p2 as usize, at[t], "jump target of {op:?}");
        }
        if let Op::Call(s) = op {
            assert_eq!(insn.p2 as usize, sub_addr[*s], "Gosub target");
        }
    }

    let mut rows = Vec::new();
    loop {
        match prog.step() {
            Ok(StepResult::Row) => rows.push(match prog.column_value(0) {
                sqlite_vdbe::Value::Null => None,
                sqlite_vdbe::Value::Integer(i) => Some(i),
                other => panic!("unexpected {other:?}"),
            }),
            Ok(StepResult::Done) => break,
            Err(e) => panic!("runtime error: {e}"),
        }
        assert!(rows.len() <= 10_000, "runaway program");
    }
    assert_eq!(rows, interpret(&p));
}
