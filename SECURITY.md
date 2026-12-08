# Security

This crate aims to make memory errors impossible from safe Rust: a program
built with `ProgramBuilder` either runs within bounds or is rejected by
`finish`, apart from the run-time rules the documentation states (such as
not reading a cursor after `Close`) and `Insn::Raw`, which bypasses the
checks. A crash, out-of-bounds access or use-after-free reachable from safe
code otherwise is a security bug, even if it needs an unusual program.

Please report one privately, through GitHub's
[private vulnerability reporting](https://github.com/el-yawd/sqlite-vdbe/security/advisories/new),
rather than in a public issue. Include a program that reproduces it if you
can.

Vulnerabilities in SQLite itself belong to the
[SQLite project](https://sqlite.org/support.html); this crate bundles a
specific SQLite version (see `README.md`) and updates it when needed.

Only the latest release receives fixes.
