//! Multi-error diagnostics (teptris#249): every confirmed error in one
//! pass, in source order, agreeing with the default parse on the first.

use teptris::{diagnostics, diagnostics_with, loads, LoadOptions};

const ERR_SYNTAX: i32 = 2;
const ERR_SEMANTIC: i32 = 3;

#[test]
fn independent_errors_in_source_order() {
    let src = b"ok1 = 1\n\
x1 =\n\
ok2 = 2\n\
x2 = \"unterminated\n\
ok3 = 3\n\
[bad\n\
ok4 = 4\n\
x4 = @\n\
ok5 = 5\n\
x5 = 1 1\n";
    let diags = diagnostics(src);
    assert_eq!(diags.len(), 5);
    let want_lines = [2usize, 4, 6, 8, 10];
    let mut prev_off = 0usize;
    for (i, d) in diags.iter().enumerate() {
        assert_ne!(d.status, teptris::TEPTRIS_OK, "diag {i}");
        assert_eq!(d.line, want_lines[i], "diag {i}");
        assert!(d.column >= 1, "diag {i}");
        assert!(!d.message.is_empty(), "diag {i}");
        assert!(d.span.0 >= prev_off, "diag {i}");
        assert_eq!(d.span.0, d.span.1, "diag {i}: E5 point span");
        prev_off = d.span.0;
    }
}

#[test]
fn ten_independent_errors_yield_ten() {
    let mut src = String::new();
    for i in 0..10 {
        src += &format!("ok{i} = {i}\n");
        src += &format!("bad{i} =\n");
    }
    let diags = diagnostics(src.as_bytes());
    assert_eq!(diags.len(), 10);
    for (i, d) in diags.iter().enumerate() {
        assert_eq!(d.line, 2 * i + 2, "diag {i}");
    }
}

#[test]
fn valid_document_yields_none() {
    let src = b"# comment\n\
title = \"demo\"\n\
nums = [1, 2, 3]\n\
bio = \"\"\"\n\
multi\n\
line\"\"\"\n\
[owner]\n\
name = 'x'\n";
    assert!(diagnostics(src).is_empty());
}

#[test]
fn first_error_matches_default_parse() {
    let src = b"a = 1\nb = [1, 2\nc = 3\nd = @\n";
    let err = loads(src).unwrap_err();
    let diags = diagnostics(src);
    assert!(!diags.is_empty());
    let d0 = &diags[0];
    assert_eq!(d0.status, err.status);
    assert_eq!(d0.line, err.line);
    assert_eq!(d0.column, err.column);
    assert_eq!(d0.span, (err.start_offset, err.end_offset));
    assert_eq!(d0.message, err.message);
}

#[test]
fn semantic_errors_are_collected() {
    let src = b"a = 1\na = 2\nbad =\nc = 3\n";
    let diags = diagnostics(src);
    assert_eq!(diags.len(), 2);
    assert_eq!(diags[0].status, ERR_SEMANTIC);
    assert_eq!(diags[0].line, 2);
    assert_eq!(diags[1].status, ERR_SYNTAX);
    assert_eq!(diags[1].line, 3);
}

#[test]
fn broken_statement_yields_one_diagnostic() {
    let src = b"a = [1, 2,\n     @,\n     3]\nb = 4\n";
    let diags = diagnostics(src);
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].line, 2);
}

#[test]
fn options_flow_through_diagnostics_with() {
    let src = b"s = \"\\e\"\n";
    assert!(diagnostics(src).is_empty());
    let strict = LoadOptions::strict_toml_1_0(true);
    let diags = diagnostics_with(src, &strict);
    assert_eq!(diags.len(), 1);
    assert!(!diags[0].message.is_empty());
    assert!(loads(src).is_ok());
    assert!(teptris::loads_with(src, &strict).is_err());
}

#[test]
fn empty_input_is_valid() {
    assert!(diagnostics(b"").is_empty());
}
