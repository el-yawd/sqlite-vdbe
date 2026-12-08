//! Shared by the ephyra properties that order values: a pool of values that
//! collide under the collations, and a comparator that asks SQL.

#![allow(dead_code)]

use std::cmp::Ordering;

use ephyra::Arbitrary;
use sqlite_vdbe::{Collation, Connection, Insn, ProgramBuilder, Reg, StepResult, Value as V};

/// Values that collide: `'a'`, `'A'`, `'a '`; `1`, `1.0`.
pub fn pool() -> Vec<V> {
    vec![
        V::Null,
        V::Integer(-1),
        V::Integer(0),
        V::Integer(1),
        V::Integer(2),
        V::Real(-0.5),
        V::Real(1.0),
        V::Real(1.5),
        V::Text(String::new()),
        V::Text("a".into()),
        V::Text("A".into()),
        V::Text("a ".into()),
        V::Text("ab".into()),
        V::Text("b".into()),
        V::Text("B".into()),
        V::Blob(vec![]),
        V::Blob(vec![0]),
        V::Blob(vec![1]),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Arbitrary)]
pub enum Coll {
    Binary,
    NoCase,
    RTrim,
}

impl Coll {
    pub fn collation(self) -> Collation {
        match self {
            Coll::Binary => Collation::Binary,
            Coll::NoCase => Collation::NoCase,
            Coll::RTrim => Collation::RTrim,
        }
    }
}

/// Compares two values the way SQL does, one prepared statement per collation.
pub struct Comparator {
    conn: Connection,
}

impl Comparator {
    pub fn new() -> Comparator {
        Comparator {
            conn: Connection::open_in_memory().unwrap(),
        }
    }

    fn sql_int(&self, sql: &str, a: &V, b: &V) -> i64 {
        let mut s = self.conn.prepare(sql).unwrap();
        s.bind(1, a).unwrap();
        s.bind(2, b).unwrap();
        assert_eq!(s.step().unwrap(), StepResult::Row);
        s.column_int64(0)
    }

    pub fn value(&self, a: &V, b: &V, coll: Coll) -> Ordering {
        match (a, b) {
            (V::Null, V::Null) => return Ordering::Equal,
            (V::Null, _) => return Ordering::Less,
            (_, V::Null) => return Ordering::Greater,
            _ => {}
        }
        let c = coll.collation().name();
        if self.sql_int(&format!("SELECT ?1 = ?2 COLLATE {c}"), a, b) == 1 {
            Ordering::Equal
        } else if self.sql_int(&format!("SELECT ?1 < ?2 COLLATE {c}"), a, b) == 1 {
            Ordering::Less
        } else {
            Ordering::Greater
        }
    }

    /// Compare `entry` with `probe` on the first `probe.len()` fields.
    pub fn key(&self, fields: &[(Coll, bool)], entry: &[V], probe: &[V]) -> Ordering {
        for (i, p) in probe.iter().enumerate() {
            let (coll, desc) = fields[i];
            let o = self.value(&entry[i], p, coll);
            let o = if desc { o.reverse() } else { o };
            if o != Ordering::Equal {
                return o;
            }
        }
        Ordering::Equal
    }
}

pub fn load(b: &mut ProgramBuilder, v: &V, dest: Reg) {
    b.add(match v {
        V::Null => Insn::Null { dest, count: 0 },
        V::Integer(i) => Insn::Int64 { value: *i, dest },
        V::Real(r) => Insn::Real { value: *r, dest },
        V::Text(t) => Insn::String8 {
            value: t.clone(),
            dest,
        },
        V::Blob(v) => Insn::Blob {
            value: v.clone(),
            dest,
        },
    });
}

pub fn load_key(b: &mut ProgramBuilder, k: &[V], start: Reg) {
    for (i, v) in k.iter().enumerate() {
        load(b, v, start + i as i32);
    }
}

pub fn same_rows(a: &[Vec<V>], b: &[Vec<V>]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| {
            x.len() == y.len()
                && x.iter().zip(y).all(|(u, v)| match (u, v) {
                    (V::Real(p), V::Real(q)) => p.to_bits() == q.to_bits(),
                    _ => u == v,
                })
        })
}
