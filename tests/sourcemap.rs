//! Source-map spans (teptris#250): byte-exact statement spans over the
//! parse input and dotted-path value lookup on `Document`.

use teptris::{Document, SpanKind};

const SRC: &str = "# header comment\n\
title = \"demo\"  # inline\n\
\n\
[owner]\n\
name = 'x'\n\
bio = \"\"\"\n\
multi\n\
line\"\"\"\n\
[items]\n\
a.b = [1, 2,\n  3]\n\
[[tools]]\n\
x = { k = 1 }\n";

fn slice(src: &str, start: usize, end: usize) -> &str {
    &src[start..end]
}

#[test]
fn statement_slices_are_byte_exact() {
    let doc = Document::parse(SRC.as_bytes()).unwrap();
    let spans = doc.sourcemap().expect("parsed document has a source map");
    assert_eq!(spans.len(), 10);

    struct Want {
        kind: SpanKind,
        text: &'static str,
        key: &'static str,
        value: Option<&'static str>,
        line: usize,
        column: usize,
    }
    let want = [
        Want {
            kind: SpanKind::Comment,
            text: "# header comment",
            key: "",
            value: None,
            line: 1,
            column: 1,
        },
        Want {
            kind: SpanKind::KeyValue,
            text: "title = \"demo\"",
            key: "title",
            value: Some("\"demo\""),
            line: 2,
            column: 1,
        },
        Want {
            kind: SpanKind::Comment,
            text: "# inline",
            key: "",
            value: None,
            line: 2,
            column: 17,
        },
        Want {
            kind: SpanKind::Table,
            text: "[owner]",
            key: "owner",
            value: None,
            line: 4,
            column: 1,
        },
        Want {
            kind: SpanKind::KeyValue,
            text: "name = 'x'",
            key: "name",
            value: Some("'x'"),
            line: 5,
            column: 1,
        },
        Want {
            kind: SpanKind::KeyValue,
            text: "bio = \"\"\"\nmulti\nline\"\"\"",
            key: "bio",
            value: Some("\"\"\"\nmulti\nline\"\"\""),
            line: 6,
            column: 1,
        },
        Want {
            kind: SpanKind::Table,
            text: "[items]",
            key: "items",
            value: None,
            line: 9,
            column: 1,
        },
        Want {
            kind: SpanKind::KeyValue,
            text: "a.b = [1, 2,\n  3]",
            key: "a.b",
            value: Some("[1, 2,\n  3]"),
            line: 10,
            column: 1,
        },
        Want {
            kind: SpanKind::TableArray,
            text: "[[tools]]",
            key: "tools",
            value: None,
            line: 12,
            column: 1,
        },
        Want {
            kind: SpanKind::KeyValue,
            text: "x = { k = 1 }",
            key: "x",
            value: Some("{ k = 1 }"),
            line: 13,
            column: 1,
        },
    ];

    for (i, w) in want.iter().enumerate() {
        let s = &spans[i];
        assert_eq!(s.kind, w.kind, "entry {i}");
        assert_eq!(slice(SRC, s.start, s.end), w.text, "entry {i}");
        assert_eq!(s.line, w.line, "entry {i}");
        assert_eq!(s.column, w.column, "entry {i}");
        match w.kind {
            SpanKind::Comment => {
                assert!(s.key.is_none(), "entry {i}: comment has no key");
                assert_eq!((s.value_start, s.value_end), (0, 0), "entry {i}");
            }
            _ => {
                assert_eq!(s.key.as_deref(), Some(w.key), "entry {i}");
                assert_eq!(slice(SRC, s.key_start, s.key_end), w.key, "entry {i}");
                match w.value {
                    Some(v) => {
                        assert_eq!(slice(SRC, s.value_start, s.value_end), v, "entry {i}");
                    }
                    None => assert_eq!(
                        (s.value_start, s.value_end),
                        (0, 0),
                        "entry {i}: non-keyvalue has no value span"
                    ),
                }
            }
        }
    }
}

#[test]
fn find_round_trips_dotted_paths() {
    let src = "top = 1\n\
[owner]\n\
name = \"x\"\n\
sub.deep = 2\n\
[items]\n\
count = 3\n\
[a.b]\n\
c = 4\n";
    let doc = Document::parse(src.as_bytes()).unwrap();
    let cases: &[(&str, Option<&str>)] = &[
        ("top", Some("1")),
        ("owner.name", Some("\"x\"")),
        ("owner.sub.deep", Some("2")),
        ("owner.deep", None), /* not a statement */
        ("items.count", Some("3")),
        ("a.b.c", Some("4")),
        ("missing", None),
        ("", None),
    ];
    for &(path, expected) in cases {
        match (doc.span(path), expected) {
            (Some((s, e)), Some(want)) => {
                assert_eq!(slice(src, s, e), want, "path {path}");
            }
            (None, None) => {}
            (got, want) => panic!("path {path}: got {got:?}, want {want:?}"),
        }
    }
}

#[test]
fn crlf_and_quoted_keys() {
    let src = "a = 1\r\n\
[\"t.1\"]\r\n\
\"k\" = 'v'\r\n\
# c\r\n";
    let doc = Document::parse(src.as_bytes()).unwrap();
    let spans = doc.sourcemap().expect("source map");
    assert_eq!(spans.len(), 4);

    assert_eq!(spans[0].kind, SpanKind::KeyValue);
    assert_eq!(slice(src, spans[0].start, spans[0].end), "a = 1");
    assert_eq!(spans[0].line, 1);

    assert_eq!(spans[1].kind, SpanKind::Table);
    assert_eq!(slice(src, spans[1].start, spans[1].end), "[\"t.1\"]");
    assert_eq!(spans[1].key.as_deref(), Some("\"t.1\""));
    assert_eq!(spans[1].line, 2);

    assert_eq!(spans[2].kind, SpanKind::KeyValue);
    assert_eq!(slice(src, spans[2].start, spans[2].end), "\"k\" = 'v'");
    assert_eq!(spans[2].key.as_deref(), Some("\"k\""));
    assert_eq!(slice(src, spans[2].value_start, spans[2].value_end), "'v'");
    assert_eq!(spans[2].line, 3);
    assert_eq!(spans[2].column, 1);

    assert_eq!(spans[3].kind, SpanKind::Comment);
    assert_eq!(slice(src, spans[3].start, spans[3].end), "# c");
    assert_eq!(spans[3].line, 4);
    assert!(spans[3].key.is_none());

    /* the section path is matched textually, as in teptris_edit_scalar */
    let (s, e) = doc.span("\"t.1\".k").expect("quoted path resolves");
    assert_eq!(slice(src, s, e), "'v'");
}
