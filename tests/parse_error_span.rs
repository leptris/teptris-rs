//! E5 error spans (teptris#111 residual): `ParseError` carries the
//! engine's machine-readable byte offset span — a point span, so
//! `start_offset == end_offset` is the offset of the offending position
//! into the parse input.

use teptris::{loads, Document, LoadOptions, ParseError};

fn doc_err(input: &[u8]) -> ParseError {
    match Document::parse(input) {
        Err(e) => e,
        Ok(_) => panic!(
            "expected a parse error for {:?}",
            String::from_utf8_lossy(input)
        ),
    }
}

#[test]
fn parse_errors_carry_the_engine_byte_span() {
    let cases: &[(&str, usize)] = &[
        ("a = ", 4),            /* at EOF, after '=' */
        ("a = 1\nb = = 2", 10), /* the value position at the first '=' */
        ("a\x01 = 1", 1),       /* the invalid control byte */
    ];
    for &(src, off) in cases {
        let e = doc_err(src.as_bytes());
        assert_eq!(e.start_offset, off, "input {src:?}");
        assert_eq!(e.end_offset, e.start_offset, "input {src:?}");
        assert_eq!(&src[e.start_offset..e.end_offset], "");
    }
}

#[test]
fn bad_value_bad_header_and_unterminated_string() {
    let cases: &[(&str, usize, usize)] = &[
        /* (input, offset, 1-based line) */
        ("a = 1\nb = @\n", 10, 2),
        ("[bad\n", 4, 1),
        ("a = \"unterminated\n", 17, 1),
    ];
    for &(src, off, line) in cases {
        let e = loads(src.as_bytes()).unwrap_err();
        assert_eq!(e.start_offset, off, "input {src:?}");
        assert_eq!(e.end_offset, off, "input {src:?}");
        assert_eq!(e.line, line, "input {src:?}");
        assert!(e.start_offset <= src.len());
        assert!(e.start_offset < src.len(), "input {src:?}");
        assert_eq!(e.end_offset, e.start_offset);
    }
    /* the bad-value span points AT the offending byte */
    let src = "a = 1\nb = @\n";
    let e = doc_err(src.as_bytes());
    assert_eq!(&src[e.start_offset..e.start_offset + 1], "@");
    assert_eq!(&src[e.start_offset..e.end_offset], "");
}

#[test]
fn every_constructor_path_carries_the_span() {
    let src = "a = 1\nb = @\n";
    let want = (10usize, 10usize);

    let e = doc_err(src.as_bytes());
    assert_eq!((e.start_offset, e.end_offset), want);

    let e = match Document::parse_buf(src.as_bytes().to_vec()) {
        Err(e) => e,
        Ok(_) => panic!("expected a parse error"),
    };
    assert_eq!((e.start_offset, e.end_offset), want);

    let e = loads(src.as_bytes()).unwrap_err();
    assert_eq!((e.start_offset, e.end_offset), want);

    let strict = LoadOptions::strict_toml_1_0(true);
    let e = match Document::parse_with(src.as_bytes(), &strict) {
        Err(e) => e,
        Ok(_) => panic!("expected a parse error"),
    };
    assert_eq!((e.start_offset, e.end_offset), want);

    let e = match Document::parse_buf_with(src.as_bytes().to_vec(), &strict) {
        Err(e) => e,
        Ok(_) => panic!("expected a parse error"),
    };
    assert_eq!((e.start_offset, e.end_offset), want);
}

#[test]
fn strict_mode_errors_also_carry_the_span() {
    let strict = LoadOptions::strict_toml_1_0(true);
    let src = "a = 1\ns = \"\\e\"\n";
    let e = match Document::parse_with(src.as_bytes(), &strict) {
        Err(e) => e,
        Ok(_) => panic!("expected a strict-mode parse error"),
    };
    assert_eq!(e.start_offset, e.end_offset);
    assert!(e.start_offset <= src.len());
    assert_eq!(e.line, 2);
}
