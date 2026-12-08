//! How an index orders its keys (SQLite's `KeyInfo`).

/// A collating sequence: how two TEXT values compare. Other values compare
/// the same under every collation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum Collation {
    /// Byte by byte (`memcmp`).
    #[default]
    Binary,
    /// Like `Binary`, but ASCII letters compare case-insensitively.
    NoCase,
    /// Like `Binary`, but trailing spaces are ignored.
    RTrim,
}

impl Collation {
    /// The name SQLite knows it by.
    pub const fn name(self) -> &'static str {
        match self {
            Collation::Binary => "BINARY",
            Collation::NoCase => "NOCASE",
            Collation::RTrim => "RTRIM",
        }
    }
}

/// One key field of an index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct KeyField {
    /// How TEXT values in this field compare.
    pub collation: Collation,
    /// Order this field descending.
    pub desc: bool,
}

/// How an index (or sorter, or `Compare`) orders its keys: one [`KeyField`]
/// per key field, then `extra` fields (such as a trailing rowid) that only
/// compare when every key field is equal, in ascending BINARY order.
///
/// ```
/// use sqlite_vdbe::{Collation, KeyInfo};
///
/// // (name COLLATE NOCASE, age DESC), plus a rowid.
/// let k = KeyInfo::new(2).collation(0, Collation::NoCase).desc(1).with_extra(1);
/// assert_eq!(k.num_columns(), 3);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct KeyInfo {
    /// The key fields, in order.
    pub fields: Vec<KeyField>,
    /// Fields after the key fields.
    pub extra: u16,
}

impl KeyInfo {
    /// `n` key fields, each ascending and BINARY.
    pub fn new(n: usize) -> KeyInfo {
        KeyInfo {
            fields: vec![KeyField::default(); n],
            extra: 0,
        }
    }

    /// Set the collating sequence of key field `i`.
    pub fn collation(mut self, i: usize, collation: Collation) -> KeyInfo {
        self.fields[i].collation = collation;
        self
    }

    /// Order key field `i` descending.
    pub fn desc(mut self, i: usize) -> KeyInfo {
        self.fields[i].desc = true;
        self
    }

    /// Add `extra` fields after the key fields.
    pub fn with_extra(mut self, extra: u16) -> KeyInfo {
        self.extra = extra;
        self
    }

    /// Key fields plus extra fields: the number of columns in a record.
    pub fn num_columns(&self) -> i32 {
        self.fields.len() as i32 + self.extra as i32
    }
}
