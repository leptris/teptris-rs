//! teptris-rs#127: streaming `Writer`, `Value::RawNumber` exact numeric
//! passthrough and `FloatStyle::Ruby` (Ruby toml-rb parity).
//!
//! Goldens mirror LutaML's Ruby-recorded TOML fixtures (lutaml-rs
//! 07db1108: tests/fixtures/format_parity, format_options,
//! temporal_parity_oracle) and Ruby 4.1.0 `Float#inspect`.

use std::cell::RefCell;
use std::io::{self, Write};
use std::rc::Rc;

use teptris::{
    dump, dump_with, loads, Datetime, DatetimeKind, EmitOptions, Error, FloatStyle, StringStyle,
    Table, Value, Writer, WriterError, TEPTRIS_ERR_ARG, TEPTRIS_ERR_STATE, TEPTRIS_ERR_SYNTAX,
};

fn table(entries: Vec<(&str, Value)>) -> Value {
    Value::Table(Table::from_entries(
        entries
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    ))
}

fn engine_status(err: WriterError) -> i32 {
    match err {
        WriterError::Engine(Error(code)) => code,
        WriterError::Io(e) => panic!("expected an engine error, got io: {e}"),
    }
}

#[test]
fn float_style_ruby_matches_ruby_float_inspect() {
    // Ruby 4.1.0 `Float#inspect` goldens (the toml-rb Float rule; the
    // fixed 17-digit row is the decpt-16 branch of Ruby's flo_to_s).
    let cases: &[(&str, &str)] = &[
        ("0.0", "0.0"),
        ("-0.0", "-0.0"),
        ("1.0", "1.0"),
        ("1.5", "1.5"),
        ("0.1", "0.1"),
        ("100000000000000.0", "100000000000000.0"),
        ("1e15", "1.0e+15"),
        ("1e16", "1.0e+16"),
        ("999999999999999.0", "999999999999999.0"),
        ("0.0001", "0.0001"),
        ("1e-5", "1.0e-05"),
        ("1.5e-5", "1.5e-05"),
        ("9007199254740992.0", "9.007199254740992e+15"),
        ("1600979497362037.25", "1600979497362037.2"),
        ("5e-324", "5.0e-324"),
        ("1.7976931348623157e308", "1.7976931348623157e+308"),
        ("123456.789", "123456.789"),
        ("1e20", "1.0e+20"),
        ("1e14", "100000000000000.0"),
        ("1e-4", "0.0001"),
        ("inf", "inf"),
        ("-inf", "-inf"),
        ("nan", "nan"),
    ];
    let ruby_only = EmitOptions {
        string_style: StringStyle::Literal,
        float_style: FloatStyle::Ruby,
    };
    for (input, wire) in cases {
        let v = loads(format!("x = {input}\n").as_bytes()).unwrap();
        let expected = format!("x = {wire}\n");
        assert_eq!(dump_with(&v, &ruby_only).unwrap(), expected, "{input}");
        // EmitOptions::toml_rb() is Basic strings + Ruby floats
        assert_eq!(
            dump_with(&v, &EmitOptions::toml_rb()).unwrap(),
            expected,
            "{input}"
        );
    }
    // the terse default is unchanged
    let v = loads(b"x = 1e15\n").unwrap();
    assert_eq!(dump(&v).unwrap(), "x = 1000000000000000.0\n");
    assert_eq!(dump_with(&v, &ruby_only).unwrap(), "x = 1.0e+15\n");
    // floats inside arrays, inline tables and sections spell per option
    let doc =
        teptris::Document::parse(b"a = [1e15, 1e-5]\nit = {r = 1e15}\n[t]\nv = 1e15\n").unwrap();
    assert_eq!(
        doc.to_toml_string_with(&EmitOptions::toml_rb()).unwrap(),
        "a = [1.0e+15, 1.0e-05]\nit = {r = 1.0e+15}\n[t]\nv = 1.0e+15\n"
    );
}

#[test]
fn raw_number_passthrough_big_integer_and_bigdecimal_lexemes() {
    // Lexemes from LutaML's Ruby BigDecimal / big-integer golden values
    // (tests/values.rs: ruby_integer_encode_text, ruby_bigdecimal_to_s,
    // BigDecimal#inspect "0.15e1").
    let v = table(vec![
        (
            "big",
            Value::RawNumber("900719925474099312345678901234567890".into()),
        ),
        (
            "max",
            Value::RawNumber("1234567890123456789012345678901234567890".into()),
        ),
        ("dec", Value::RawNumber("0.15e1".into())),
        ("dec2", Value::RawNumber("0.12345e3".into())),
        ("fixed", Value::RawNumber("1.2300".into())),
        ("neg", Value::RawNumber("-0.5e0".into())),
        (
            "bytes",
            Value::Array(vec![
                Value::RawNumber("0x1F".into()),
                Value::RawNumber("0o17".into()),
                Value::RawNumber("0b1010".into()),
            ]),
        ),
        (
            "inline",
            table(vec![("n", Value::RawNumber("0.123e3".into()))]),
        ),
    ]);
    let out = dump_with(&v, &EmitOptions::toml_rb()).unwrap();
    assert_eq!(
        out,
        "big = 900719925474099312345678901234567890\n\
         max = 1234567890123456789012345678901234567890\n\
         dec = 0.15e1\n\
         dec2 = 0.12345e3\n\
         fixed = 1.2300\n\
         neg = -0.5e0\n\
         bytes = [0x1F, 0o17, 0b1010]\n\
         [inline]\n\
         n = 0.123e3\n"
    );
    assert_eq!(v.get("dec").and_then(Value::as_raw_number), Some("0.15e1"));

    // valid raw lexemes re-parse to the expected numeric values
    let small = table(vec![
        ("dec", Value::RawNumber("0.15e1".into())),
        ("hex", Value::RawNumber("0x1F".into())),
        ("under", Value::RawNumber("1_000_000".into())),
    ]);
    let reparsed = loads(dump(&small).unwrap().as_bytes()).unwrap();
    assert_eq!(reparsed.get("dec").and_then(Value::as_float), Some(1.5));
    assert_eq!(reparsed.get("hex").and_then(Value::as_integer), Some(31));
    assert_eq!(
        reparsed.get("under").and_then(Value::as_integer),
        Some(1_000_000)
    );

    // the engine validates the lexeme: non-numbers are TEPTRIS_ERR_ARG
    for bad in ["", "abc", "1.", ".5", "01", "1__0", "0x", "+", "1 2"] {
        let v = table(vec![("x", Value::RawNumber(bad.into()))]);
        match dump_with(&v, &EmitOptions::toml_rb()) {
            Err(Error(code)) => assert_eq!(code, TEPTRIS_ERR_ARG, "lexeme {bad:?}"),
            Ok(out) => panic!("lexeme {bad:?} was accepted: {out:?}"),
        }
    }

    // the DOM-builder fallback (a key over the op grammar's 255-byte
    // cap) cannot carry RawNumber and refuses it
    let long_key = "k".repeat(300);
    let v = Value::Table(Table::from_entries(vec![(
        long_key,
        Value::RawNumber("1.5".into()),
    )]));
    match dump(&v) {
        Err(Error(code)) => assert_eq!(code, TEPTRIS_ERR_ARG),
        Ok(out) => panic!("builder path carried a RawNumber: {out:?}"),
    }
}

#[test]
fn lutaml_format_parity_toml_goldens() {
    // lutaml-rs 07db1108 tests/fixtures/format_parity/cases.json "toml"
    // (generated with Ruby toml_rb; keys sorted like LutaML's to_toml).
    let cases: &[(&str, &str, &str)] = &[
        (
            "toml-0",
            "title = \"a\" # trailing comment\n# full line\ncount = 3\n",
            "count = 3\ntitle = \"a\"\n",
        ),
        ("toml-1", "title = 'single'\n", "title = \"single\"\n"),
        (
            "toml-2",
            "title = \"has # hash\"\n",
            "title = \"has # hash\"\n",
        ),
        (
            "toml-3",
            "title = \"esc \\\"quote\\\" \\\\ slash\\ttab\"\n",
            "title = \"esc \\\"quote\\\" \\\\ slash\\ttab\"\n",
        ),
        (
            "toml-4",
            "title = \"\"\"multi\nline\"\"\"\n",
            "title = \"multi\\nline\"\n",
        ),
        (
            "toml-6",
            "note = \"line1\\nline2\"\n",
            "note = \"line1\\nline2\"\n",
        ),
        (
            "toml-7",
            "title = \"line1\\nline2\"\n",
            "title = \"line1\\nline2\"\n",
        ),
    ];
    for (id, input, expected) in cases {
        let v = loads(input.as_bytes()).unwrap();
        let sorted = sorted_tables(v);
        assert_eq!(
            dump_with(&sorted, &EmitOptions::toml_rb()).unwrap(),
            *expected,
            "{id}"
        );
    }
    // toml-invalid-escape: `title = "bad \^"`
    let err = loads(b"title = \"bad \\^\"\n").unwrap_err();
    assert_eq!(err.status, TEPTRIS_ERR_SYNTAX);

    // lutaml-rs format_options/cases.json "toml": to_toml ==
    // to_toml_with_options (Ruby TOML adapters ignore options)
    let long = "a very long title a very long title a very long title a very long title a very long title ";
    let expected = format!("title = \"{long}\"\n");
    let v = loads(expected.as_bytes()).unwrap();
    assert_eq!(dump_with(&v, &EmitOptions::toml_rb()).unwrap(), expected);
}

fn sorted_tables(v: Value) -> Value {
    match v {
        Value::Table(t) => {
            let mut entries = t.into_entries();
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            Value::Table(Table::from_entries(
                entries
                    .into_iter()
                    .map(|(k, x)| (k, sorted_tables(x)))
                    .collect(),
            ))
        }
        Value::Array(items) => Value::Array(items.into_iter().map(sorted_tables).collect()),
        other => other,
    }
}

#[test]
fn key_quoting_matches_toml_rb_basic_escaping() {
    // toml-rb quote_key: bare keys stay bare; every other key is a
    // basic string with toml-rb's escapes and uppercase \uXXXX.
    let v = Value::Table(Table::from_entries(vec![
        ("bare-key_1".into(), Value::Integer(1)),
        ("a.b".into(), Value::Integer(2)),
        ("say \"hi\"".into(), Value::Integer(3)),
        ("back\\slash".into(), Value::Integer(4)),
        ("tab\there".into(), Value::Integer(5)),
        ("ctrl\u{1}".into(), Value::Integer(6)),
        ("del\u{7f}".into(), Value::Integer(7)),
        ("it's".into(), Value::Integer(8)),
    ]));
    let expected = "bare-key_1 = 1\n\
                    \"a.b\" = 2\n\
                    \"say \\\"hi\\\"\" = 3\n\
                    \"back\\\\slash\" = 4\n\
                    \"tab\\there\" = 5\n\
                    \"ctrl\\u0001\" = 6\n\
                    \"del\\u007F\" = 7\n\
                    \"it's\" = 8\n";
    assert_eq!(dump_with(&v, &EmitOptions::toml_rb()).unwrap(), expected);
    // the literal-first default is unchanged
    assert_eq!(
        dump(&v).unwrap(),
        "bare-key_1 = 1\n\
         'a.b' = 2\n\
         'say \"hi\"' = 3\n\
         'back\\slash' = 4\n\
         'tab\there' = 5\n\
         \"ctrl\\u0001\" = 6\n\
         \"del\\u007F\" = 7\n\
         \"it's\" = 8\n"
    );
}

#[test]
fn temporal_parity_toml_datetime_spellings() {
    // LutaML temporal_parity_oracle.rb (toml_rb): `%Y-%m-%dT%H:%M:%S`
    // + trimmed 9-digit fraction + zone (`Z` for +00:00); local date
    // and local time likewise.
    let src = "date = 2024-02-29\n\
               local_time = 12:34:56\n\
               frac_time = 12:34:56.500\n\
               local_dt = 2024-01-01T12:00:00\n\
               utc = 2024-01-01T12:00:00Z\n\
               frac_utc = 2024-01-01T12:00:00.500Z\n\
               offset = 2024-01-01T12:00:00+08:00\n\
               frac_offset = 2024-01-01T12:00:00.001234+05:30\n";
    let v = loads(src.as_bytes()).unwrap();
    let expected = "date = 2024-02-29\n\
                    local_time = 12:34:56\n\
                    frac_time = 12:34:56.5\n\
                    local_dt = 2024-01-01T12:00:00\n\
                    utc = 2024-01-01T12:00:00Z\n\
                    frac_utc = 2024-01-01T12:00:00.5Z\n\
                    offset = 2024-01-01T12:00:00+08:00\n\
                    frac_offset = 2024-01-01T12:00:00.001234+05:30\n";
    assert_eq!(dump_with(&v, &EmitOptions::toml_rb()).unwrap(), expected);
}

#[test]
fn writer_granular_api_matches_dump_with() {
    let mut w = Writer::with_options(Vec::new(), &EmitOptions::toml_rb()).unwrap();
    w.key("title").unwrap();
    w.string("a").unwrap();
    w.key("count").unwrap();
    w.integer(3).unwrap();
    w.key("ratio").unwrap();
    w.float(1e15).unwrap();
    w.key("big").unwrap();
    w.raw_number("900719925474099312345678901234567890")
        .unwrap();
    w.key("dec").unwrap();
    w.raw_number("0.15e1").unwrap();
    w.key("arr").unwrap();
    w.begin_array().unwrap();
    w.integer(1).unwrap();
    w.float(1e-5).unwrap();
    w.begin_inline_table().unwrap();
    w.key("k").unwrap();
    w.string("v").unwrap();
    w.end_inline_table().unwrap();
    w.end_array().unwrap();
    w.begin_table("server").unwrap();
    w.key("host").unwrap();
    w.string("localhost").unwrap();
    w.key("when").unwrap();
    w.datetime(&Datetime {
        kind: DatetimeKind::Offset,
        year: 2024,
        month: 1,
        day: 1,
        hour: 12,
        minute: 0,
        second: 0,
        nanosecond: 500_000_000,
        offset_seconds: Some(0),
    })
    .unwrap();
    w.begin_table("tls").unwrap();
    w.key("enabled").unwrap();
    w.boolean(true).unwrap();
    w.end_table().unwrap();
    w.end_table().unwrap();
    w.begin_array_of_tables("items").unwrap();
    w.begin_table_element().unwrap();
    w.key("name").unwrap();
    w.string("first").unwrap();
    w.end_table_element().unwrap();
    w.begin_table_element().unwrap();
    w.key("name").unwrap();
    w.string("second").unwrap();
    w.end_table().unwrap();
    w.end_array_of_tables().unwrap();
    let out = String::from_utf8(w.finish().unwrap()).unwrap();

    let expected = "title = \"a\"\n\
                    count = 3\n\
                    ratio = 1.0e+15\n\
                    big = 900719925474099312345678901234567890\n\
                    dec = 0.15e1\n\
                    arr = [1, 1.0e-05, {k = \"v\"}]\n\
                    [server]\n\
                    host = \"localhost\"\n\
                    when = 2024-01-01T12:00:00.5Z\n\
                    [server.tls]\n\
                    enabled = true\n\
                    [[items]]\n\
                    name = \"first\"\n\
                    [[items]]\n\
                    name = \"second\"\n";
    assert_eq!(out, expected);

    // the same document as a Value tree serializes to the same bytes
    let tree = table(vec![
        ("title", Value::String("a".into())),
        ("count", Value::Integer(3)),
        ("ratio", Value::Float(1e15)),
        (
            "big",
            Value::RawNumber("900719925474099312345678901234567890".into()),
        ),
        ("dec", Value::RawNumber("0.15e1".into())),
        (
            "arr",
            Value::Array(vec![
                Value::Integer(1),
                Value::Float(1e-5),
                table(vec![("k", Value::String("v".into()))]),
            ]),
        ),
        (
            "server",
            table(vec![
                ("host", Value::String("localhost".into())),
                (
                    "when",
                    Value::Datetime(Datetime {
                        kind: DatetimeKind::Offset,
                        year: 2024,
                        month: 1,
                        day: 1,
                        hour: 12,
                        minute: 0,
                        second: 0,
                        nanosecond: 500_000_000,
                        offset_seconds: Some(0),
                    }),
                ),
                ("tls", table(vec![("enabled", Value::Boolean(true))])),
            ]),
        ),
        (
            "items",
            Value::Array(vec![
                table(vec![("name", Value::String("first".into()))]),
                table(vec![("name", Value::String("second".into()))]),
            ]),
        ),
    ]);
    assert_eq!(dump_with(&tree, &EmitOptions::toml_rb()).unwrap(), expected);

    // value() emits inline containers; raw_number rides inside them
    let mut w = Writer::with_options(Vec::new(), &EmitOptions::default()).unwrap();
    w.key("v").unwrap();
    w.value(&Value::Array(vec![
        Value::RawNumber("0.15e1".into()),
        Value::String("it's".into()),
        Value::Integer(2),
    ]))
    .unwrap();
    w.flush().unwrap();
    assert_eq!(
        String::from_utf8(w.finish().unwrap()).unwrap(),
        "v = [0.15e1, \"it's\", 2]\n"
    );
}

#[derive(Clone)]
struct Shared(Rc<RefCell<Vec<u8>>>);

impl Write for Shared {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn writer_streams_incrementally_to_a_sink() {
    let sink = Rc::new(RefCell::new(Vec::new()));
    let mut w = Writer::with_options(Shared(sink.clone()), &EmitOptions::toml_rb()).unwrap();
    w.key("a").unwrap();
    w.integer(1).unwrap();
    assert!(
        sink.borrow().is_empty(),
        "ops stay buffered until flush or the chunk fills"
    );
    w.flush().unwrap();
    assert_eq!(String::from_utf8(sink.borrow().clone()).unwrap(), "a = 1\n");
    w.begin_table("t").unwrap();
    w.key("s").unwrap();
    w.string("x").unwrap();
    w.flush().unwrap();
    assert_eq!(
        String::from_utf8(sink.borrow().clone()).unwrap(),
        "a = 1\n[t]\ns = \"x\"\n"
    );
    w.end_table().unwrap();
    let _ = w.finish().unwrap();

    // a document past the 16 KiB op-buffer threshold reaches the sink
    // while write_value is still running, and the bytes equal dump_with
    let mut entries = Vec::new();
    for i in 0..2000 {
        entries.push((format!("k{i}"), Value::String("x".repeat(20))));
    }
    let v = Value::Table(Table::from_entries(entries));
    let expected = dump_with(&v, &EmitOptions::toml_rb()).unwrap();
    let sink = Rc::new(RefCell::new(Vec::new()));
    let mut w = Writer::with_options(Shared(sink.clone()), &EmitOptions::toml_rb()).unwrap();
    w.write_value(&v).unwrap();
    assert!(
        !sink.borrow().is_empty(),
        "the writer must flush to the sink before finish"
    );
    let _ = w.finish().unwrap();
    assert_eq!(String::from_utf8(sink.borrow().clone()).unwrap(), expected);
}

struct FailingSink {
    allow: usize,
    written: usize,
}

impl Write for FailingSink {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.written + buf.len() > self.allow {
            return Err(io::Error::other("disk full"));
        }
        self.written += buf.len();
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn writer_errors_are_reported() {
    // unclosed container: finish is TEPTRIS_ERR_STATE
    let mut w = Writer::new(Vec::new()).unwrap();
    w.begin_table("t").unwrap();
    w.key("x").unwrap();
    w.integer(1).unwrap();
    match w.finish() {
        Err(e) => assert_eq!(engine_status(e), TEPTRIS_ERR_STATE),
        Ok(out) => panic!("unclosed table accepted: {out:?}"),
    }

    // a value after a sub-table header: ERR_STATE
    let mut w = Writer::new(Vec::new()).unwrap();
    w.key("a").unwrap();
    w.integer(1).unwrap();
    w.begin_table("t").unwrap();
    w.end_table().unwrap();
    w.key("late").unwrap();
    w.integer(2).unwrap();
    match w.flush() {
        Err(e) => assert_eq!(engine_status(e), TEPTRIS_ERR_STATE),
        Ok(()) => panic!("value after a sub-table header was accepted"),
    }
    match w.flush() {
        Err(e) => assert_eq!(engine_status(e), TEPTRIS_ERR_STATE),
        Ok(()) => panic!("a poisoned writer must stay failed"),
    }

    // an invalid raw-number lexeme surfaces at flush as TEPTRIS_ERR_ARG
    let mut w = Writer::new(Vec::new()).unwrap();
    w.key("x").unwrap();
    w.raw_number("1.").unwrap();
    match w.flush() {
        Err(e) => assert_eq!(engine_status(e), TEPTRIS_ERR_ARG),
        Ok(()) => panic!("invalid raw lexeme was accepted"),
    }

    // a key over 255 bytes is refused; the writer stays usable
    let mut w = Writer::new(Vec::new()).unwrap();
    match w.key(&"k".repeat(256)) {
        Err(e) => assert_eq!(engine_status(e), TEPTRIS_ERR_ARG),
        Ok(()) => panic!("over-long key was accepted"),
    }
    w.key("ok").unwrap();
    w.integer(1).unwrap();
    assert_eq!(String::from_utf8(w.finish().unwrap()).unwrap(), "ok = 1\n");

    // write_value rolls back an over-long key and stays usable
    let bad = table(vec![
        ("fine", Value::Integer(1)),
        (&"k".repeat(300), Value::Integer(2)),
    ]);
    let mut w = Writer::new(Vec::new()).unwrap();
    match w.write_value(&bad) {
        Err(e) => assert_eq!(engine_status(e), TEPTRIS_ERR_ARG),
        Ok(()) => panic!("over-long key was accepted"),
    }
    let good = table(vec![("fine", Value::Integer(1))]);
    w.write_value(&good).unwrap();
    assert_eq!(
        String::from_utf8(w.finish().unwrap()).unwrap(),
        "fine = 1\n"
    );
    // dump_with takes the DOM-builder fallback for the long key instead
    assert_eq!(
        dump_with(&bad, &EmitOptions::default()).unwrap(),
        format!("fine = 1\n{} = 2\n", "k".repeat(300))
    );

    // sink I/O failures surface as WriterError::Io
    let mut w = Writer::with_options(
        FailingSink {
            allow: 4,
            written: 0,
        },
        &EmitOptions::default(),
    )
    .unwrap();
    w.key("x").unwrap();
    w.string("longer than four bytes").unwrap();
    match w.flush() {
        Err(WriterError::Io(e)) => assert_eq!(e.kind(), io::ErrorKind::Other),
        other => panic!("expected an io error, got {other:?}"),
    }
    match w.flush() {
        Err(e) => assert_eq!(engine_status(e), TEPTRIS_ERR_STATE),
        Ok(()) => panic!("a poisoned writer must stay failed"),
    }
}
