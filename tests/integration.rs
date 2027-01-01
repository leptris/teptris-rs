//! Round-trip and contract tests over the real shared library.

use teptris::{dump, loads, DatetimeKind, Value};

#[test]
fn loads_scalars() {
    let v = loads(b"name = \"demo\"\nport = 8080\nratio = 1.5\non = true\n").unwrap();
    assert_eq!(v.get("name").and_then(Value::as_str), Some("demo"));
    assert_eq!(v.get("port").and_then(Value::as_integer), Some(8080));
    assert_eq!(v.get("ratio").and_then(Value::as_float), Some(1.5));
    assert_eq!(v.get("on").and_then(Value::as_boolean), Some(true));
}

#[test]
fn loads_preserves_table_order() {
    let v = loads(b"zeta = 1\nalpha = 2\nmid = 3\n").unwrap();
    let t = v.as_table().unwrap();
    let keys: Vec<&str> = t.iter().map(|(k, _)| k).collect();
    assert_eq!(keys, ["zeta", "alpha", "mid"]);
}

#[test]
fn loads_nested_and_arrays() {
    let v = loads(
        b"a = 1\n[t]\nk = 1.5\narr = [1, \"two\", [3]]\n[[items]]\nid = 1\n[[items]]\nid = 2\n",
    )
    .unwrap();
    let t = v.get("t").and_then(Value::as_table).unwrap();
    assert_eq!(t.get("k").and_then(Value::as_float), Some(1.5));
    let arr = t.get("arr").and_then(Value::as_array).unwrap();
    assert_eq!(arr.len(), 3);
    assert_eq!(arr[2].as_array().unwrap()[0].as_integer(), Some(3));
    let items = v.get("items").and_then(Value::as_array).unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(
        items[1].as_table().unwrap().get("id").unwrap().as_integer(),
        Some(2)
    );
}

#[test]
fn loads_datetimes() {
    let v = loads(
        b"o = 1979-05-27T07:32:00-07:00\nl = 1979-05-27T07:32:00\nd = 1979-05-27\nt = 07:32:00\n",
    )
    .unwrap();
    let o = match v.get("o") {
        Some(Value::Datetime(dt)) => dt,
        other => panic!("expected offset datetime, got {:?}", other),
    };
    assert_eq!(o.kind, DatetimeKind::Offset);
    assert_eq!(o.year, 1979);
    assert_eq!(o.offset_seconds, Some(-25200));
    for (key, kind) in [
        ("l", DatetimeKind::LocalDateTime),
        ("d", DatetimeKind::Date),
        ("t", DatetimeKind::Time),
    ] {
        let dt = match v.get(key) {
            Some(Value::Datetime(dt)) => dt,
            other => panic!("expected datetime for {key}, got {:?}", other),
        };
        assert_eq!(dt.kind, kind);
        assert_eq!(dt.offset_seconds, None);
    }
}

#[test]
fn loads_unicode() {
    let v = loads("s = \"caf\u{e9} \u{2615}\"\n".as_bytes()).unwrap();
    assert_eq!(
        v.get("s").and_then(Value::as_str),
        Some("caf\u{e9} \u{2615}")
    );
}

#[test]
fn parse_error_carries_position() {
    let err = loads(b"a = 1\nbogus =\n").unwrap_err();
    assert!(err.message.contains("value"), "{}", err.message);
    assert_eq!(err.line, 2);
    assert!(err.column >= 8);
}

#[test]
fn roundtrip_through_dump() {
    let src = b"name = \"rt\"\nport = 8080\nneg = -12\nratio = 0.25\non = false\n[t]\nk = 1.5\n[[items]]\nid = 1\nname = \"one\"\n[[items]]\nid = 2\nname = \"two\"\n";
    let v = loads(src).unwrap();
    let toml = dump(&v).unwrap();
    let v2 = loads(toml.as_bytes()).unwrap();
    assert_eq!(v, v2, "parse(dump(v)) must equal v");
}

#[test]
fn roundtrip_datetimes_through_dump() {
    let src =
        b"o = 1979-05-27T07:32:00-07:00\nd = 1979-05-27\nt = 07:32:00\nl = 1979-05-27T07:32:00\n";
    let v = loads(src).unwrap();
    let toml = dump(&v).unwrap();
    assert_eq!(loads(toml.as_bytes()).unwrap(), v);
}

#[test]
fn roundtrip_empty_keys_through_dump() {
    // quoted empty keys are legal TOML; the engine writer used to
    // conflate an empty key with "no pending key" (engine v0.3.10
    // fix). The rust surface goes through the builder DOM (never
    // broken) - the contract is pinned here per binding.
    let src = "'' = 1\nm = {'' = 2, b = 3}\n";
    let v = loads(src.as_bytes()).unwrap();
    let toml = dump(&v).unwrap();
    assert!(toml.contains("'' = 1"), "{toml}");
    assert_eq!(loads(toml.as_bytes()).unwrap(), v);
}

#[test]
fn roundtrip_multi_pair_inline_tables_through_dump() {
    // the engine-writer regression class (leptris/teptris#150): a
    // multi-pair inline table must carry its ", " separators. The rust
    // dump path goes through the DOM emitter (never broken), but the
    // contract is pinned here so the binding's output stays valid
    // TOML against any future emit-path change.
    let src = b"[[items]]\nm = {created = 2026-01-17, weight = 9.428}\nn = {x = 1, y = 2}\n";
    let v = loads(src).unwrap();
    let toml = dump(&v).unwrap();
    assert!(
        toml.contains("created = 2026-01-17") && toml.contains("weight = 9.428"),
        "{toml}"
    );
    let v2 = loads(toml.as_bytes()).unwrap();
    assert_eq!(v, v2, "parse(dump(v)) must equal v");
}

#[test]
fn fused_dump_matches_the_parsed_document_emit() {
    // The fused writer path (Value walk -> writer op-stream) must
    // produce the same canonical bytes as the parsed document's emit
    // for every shape it covers: scalars, arrays interleaved with
    // scalars (insertion order, not deferred), sections, arrays of
    // tables, empty tables/arrays, deep nesting.
    let src = b"title = \"x\"\nn = 3\narr = [1, 2, 3]\nratio = 0.5\non = true\ndt = 1979-05-27T07:32:00Z\n[t]\na = 1\nb = 2\narr2 = [\"x\", \"y\"]\n[t.u]\nv = true\n[[items]]\nid = 1\nname = \"one\"\n[[items]]\nid = 2\nname = \"two\"\n[[items]]\nid = 3\nname = \"three\"\n[empty]\n[empties]\nlist = []\n";
    let v = loads(src).unwrap();
    let toml = dump(&v).unwrap();
    let parsed_emit = teptris::Document::parse(src)
        .unwrap()
        .to_toml_string()
        .unwrap();
    assert_eq!(toml, parsed_emit, "fused dump must equal the document emit");
    assert_eq!(loads(toml.as_bytes()).unwrap(), v);
    // canonical fixed point
    let doc2 = teptris::Document::parse(toml.as_bytes()).unwrap();
    assert_eq!(doc2.to_toml_string().unwrap(), toml);
}

#[test]
fn fused_dump_long_key_falls_back_to_the_builder() {
    // the writer op grammar caps keys at 255 bytes: longer keys take
    // the builder path and still dump correctly.
    let key = "k".repeat(300);
    let src = format!("{key} = 1\n[t]\n{key} = \"v\"\n");
    let v = loads(src.as_bytes()).unwrap();
    let toml = dump(&v).unwrap();
    assert!(toml.contains(&key), "long key must survive dump");
    assert_eq!(loads(toml.as_bytes()).unwrap(), v);
}

#[test]
fn loads_owns_its_strings_after_the_scratch_buffer_is_reused() {
    // loads() parses into a reused thread-local copy of the input: the
    // returned Value must own its strings, so a later parse must not
    // disturb an earlier value — including escape-decoded and multibyte
    // keys and values.
    let first = loads(
        "k = \"line\\nbreak \\u2615\"\n\"caf\u{e9}\" = \"\u{2615} \\U0001F600\"\n".as_bytes(),
    )
    .unwrap();
    let _second = loads(b"a = 1\nb = 2\nc = 3\n").unwrap();
    assert_eq!(
        first.get("k").and_then(Value::as_str),
        Some("line\nbreak \u{2615}")
    );
    assert_eq!(
        first.get("caf\u{e9}").and_then(Value::as_str),
        Some("\u{2615} \u{1F600}")
    );
}

#[test]
fn loads_and_dump_across_sizes_reuse_their_buffers() {
    // Alternate small, medium and oversized documents on one thread:
    // the reused scratch and op-stream buffers must not carry state
    // across calls, and an oversized op stream is dropped rather than
    // retained.
    let small = b"a = 1\n[t]\nb = \"two\"\n";
    let medium = {
        let mut s = String::new();
        for i in 0..2000 {
            s.push_str(&format!("k{i} = \"value {i}\"\n"));
        }
        s
    };
    let large = {
        // op stream well over the 256 KiB retention cap
        let mut s = String::new();
        for i in 0..45000 {
            s.push_str(&format!("k{i} = {i}\n"));
        }
        s
    };
    for src in [small, medium.as_bytes(), large.as_bytes(), small] {
        let v = loads(src).unwrap();
        let emitted = dump(&v).unwrap();
        assert_eq!(
            emitted,
            teptris::Document::parse(src)
                .unwrap()
                .to_toml_string()
                .unwrap()
        );
        assert_eq!(loads(emitted.as_bytes()).unwrap(), v);
    }
}

#[test]
fn dump_falls_back_for_long_keys_between_reused_buffer_dumps() {
    // A key over the writer op grammar's 255-byte cap takes the builder
    // path; the reused thread-local op buffer must come back clean for
    // the next fused dump.
    let key = "k".repeat(300);
    let long = format!("{key} = 1\n");
    let plain = b"a = 1\nb = [1, 2]\n";
    for _ in 0..3 {
        let v = loads(plain).unwrap();
        let out = dump(&v).unwrap();
        assert_eq!(loads(out.as_bytes()).unwrap(), v);
        let v2 = loads(long.as_bytes()).unwrap();
        let out2 = dump(&v2).unwrap();
        assert!(out2.contains(&key));
        assert_eq!(loads(out2.as_bytes()).unwrap(), v2);
    }
}

#[test]
fn loads_and_dump_are_usable_from_multiple_threads() {
    let handles: Vec<_> = (0..4)
        .map(|t| {
            std::thread::spawn(move || {
                for i in 0..200 {
                    let src = format!("t{t} = {i}\n[s]\nname = \"thread {t}-{i}\"\n");
                    let v = loads(src.as_bytes()).unwrap();
                    let out = dump(&v).unwrap();
                    assert_eq!(loads(out.as_bytes()).unwrap(), v);
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
}

#[test]
fn emit_json_is_conformance_shape() {
    let doc_toml = b"a = 1\n";
    let json = teptris::Document::parse(doc_toml)
        .unwrap()
        .to_json_string()
        .unwrap();
    assert!(json.contains("\"type\":\"integer\""), "{json}");
    assert!(json.contains("\"value\":\"1\""), "{json}");
}

#[test]
fn document_toml_string_is_canonical() {
    let doc = teptris::Document::parse(b"b = 2\na = 1\n").unwrap();
    let toml = doc.to_toml_string().unwrap();
    // canonical emit: parse(emit(d)) == d, insertion order kept
    assert!(
        toml.contains("b = 2\na = 1") || toml.contains("b = 2\r\na = 1"),
        "{toml}"
    );
}

#[test]
fn root_table_helpers() {
    let v = loads(b"x = 1\n").unwrap();
    let t = v.as_table().unwrap();
    assert_eq!(t.len(), 1);
    assert!(!t.is_empty());
}

#[test]
fn engine_version_reports() {
    // CI builds against engine main: never hard-code the minor here
    // (a stale "0.1." prefix once stopped a release lane on 0.3.0)
    let v = teptris::engine_version();
    assert!(v.split('.').count() >= 3, "engine version: {v}");
}

#[test]
fn dump_json_natural_is_host_json() {
    let v = loads(
        b"i = 42\nf = 3.5\nt = true\ns = \"hi\"\nat = 2026-10-09T12:00:00Z\nnan = nan\ninf = inf\n",
    )
    .unwrap();
    let json = teptris::dump_json_natural(&v).unwrap();
    // real numbers and booleans (no tagged "type"/"value" wrapping)
    assert!(json.contains("\"i\":42"), "{json}");
    assert!(json.contains("\"f\":3.5"), "{json}");
    assert!(json.contains("\"t\":true"), "{json}");
    // datetime as an RFC 3339 string, non-finite floats as null
    assert!(json.contains("\"at\":\"2026-10-09T12:00:00Z\""), "{json}");
    assert!(json.contains("\"nan\":null"), "{json}");
    assert!(json.contains("\"inf\":null"), "{json}");
    assert!(!json.contains("\"type\""), "{json}");
}

#[test]
fn document_json_natural_string() {
    let doc = teptris::Document::parse(b"v = 2.5\n").unwrap();
    let json = doc.to_json_natural_string().unwrap();
    assert!(json.contains("\"v\":2.5"), "{json}");
}

#[test]
fn dump_with_basic_string_style_matches_ruby_toml_rb() {
    use teptris::{dump_with, EmitOptions, FloatStyle, StringStyle};
    let src = b"material = 'clay'\nquoted = 'say \"hi\"'\napostrophe = \"it's\"\nlines = \"a\\nb\\tc\"\nesc = 'back\\slash'\n[t]\nk = 'v'\n";
    let v = loads(src).unwrap();
    let opts = EmitOptions {
        string_style: StringStyle::Basic,
        float_style: FloatStyle::Terse,
    };
    let toml = dump_with(&v, &opts).unwrap();
    assert_eq!(
        toml,
        "material = \"clay\"\nquoted = \"say \\\"hi\\\"\"\napostrophe = \"it's\"\nlines = \"a\\nb\\tc\"\nesc = \"back\\\\slash\"\n[t]\nk = \"v\"\n"
    );
    // the default stays literal-first, unchanged by the option's existence
    let def = dump(&v).unwrap();
    assert!(def.contains("material = 'clay'"), "{def}");
    assert!(def.contains("esc = 'back\\slash'"), "{def}");
    assert!(def.contains("[t]\nk = 'v'"), "{def}");
    assert_eq!(
        dump_with(&v, &EmitOptions::default()).unwrap(),
        def,
        "default EmitOptions must equal dump()"
    );
    assert_eq!(loads(toml.as_bytes()).unwrap(), v);

    // the Document path emits the same basic style
    let doc = teptris::Document::parse(src).unwrap();
    assert_eq!(doc.to_toml_string_with(&opts).unwrap(), toml);
}

#[test]
fn dump_with_basic_style_quotes_non_bare_keys_and_builder_fallback() {
    use teptris::{dump_with, EmitOptions, FloatStyle, StringStyle};
    let opts = EmitOptions {
        string_style: StringStyle::Basic,
        float_style: FloatStyle::Terse,
    };
    let v = loads(b"'a.b' = 'x'\n").unwrap();
    assert_eq!(dump_with(&v, &opts).unwrap(), "\"a.b\" = \"x\"\n");
    assert_eq!(dump(&v).unwrap(), "'a.b' = 'x'\n");
    // empty quoted keys also move to basic form under the option
    let v = loads(b"'' = 'e'\n").unwrap();
    assert_eq!(dump_with(&v, &opts).unwrap(), "\"\" = \"e\"\n");
    assert_eq!(dump(&v).unwrap(), "'' = 'e'\n");

    // keys over the op grammar's 255-byte cap take the builder path,
    // which must honour the same option
    let key = "k".repeat(300);
    let src = format!("{key} = 'v'\n");
    let v = loads(src.as_bytes()).unwrap();
    let toml = dump_with(&v, &opts).unwrap();
    assert_eq!(toml, format!("{key} = \"v\"\n"));
    assert_eq!(loads(toml.as_bytes()).unwrap(), v);
}
