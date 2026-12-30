//! Engine path lookup (engine 0.3.42, teptris#259): `Document::get` and
//! the engine's own TOML path grammar, shared by `span` and the CST
//! mutators. Paths are dotted components — bare keys, basic-quoted
//! (escapes decoded) and literal-quoted strings — plus 0-based decimal
//! indices into arrays and arrays of tables; whitespace around
//! components and dots is ignored.

use teptris::{Document, SpanKind, Value};

const ERR_ARG: i32 = teptris::TEPTRIS_ERR_ARG;
const ERR_STATE: i32 = teptris::TEPTRIS_ERR_STATE;

const DOC: &str = concat!(
    "title = \"demo\"\n",
    "count = 42\n",
    "ratio = 1.5\n",
    "enabled = true\n",
    "when = 1979-05-27T07:32:00Z\n",
    "nums = [10, 20, 30]\n",
    "pts = [{x = 1}, {x = 2}]\n",
    "\"0\" = \"zero\"\n",
    "\"my key\" = \"spaced\"\n",
    "\"quote\\\"key\" = \"quoted\"\n",
    "\"tab\\tkey\" = \"tabbed\"\n",
    "\"a.b\" = { inner = \"dot\" }\n",
    "\"A\" = \"upper\"\n",
    "\"\u{00e9}\" = \"accented\"\n",
    "[owner]\n",
    "name = \"ron\"\n",
    "[[items]]\n",
    "sku = \"A\"\n",
    "[[items]]\n",
    "sku = \"B\"\n",
);

fn get_err(doc: &Document, path: &str) -> i32 {
    match doc.get(path) {
        Err(e) => e.0,
        Ok(v) => panic!("expected an error for {path:?}, got {v:?}"),
    }
}

#[test]
fn get_value_shapes() {
    let doc = Document::parse(DOC.as_bytes()).unwrap();
    assert_eq!(
        doc.get("title").unwrap(),
        Some(Value::String("demo".to_string()))
    );
    assert_eq!(doc.get("count").unwrap(), Some(Value::Integer(42)));
    assert_eq!(doc.get("ratio").unwrap(), Some(Value::Float(1.5)));
    assert_eq!(doc.get("enabled").unwrap(), Some(Value::Boolean(true)));

    let when = doc.get("when").unwrap().unwrap();
    let dt = match when {
        Value::Datetime(dt) => dt,
        other => panic!("expected a datetime, got {other:?}"),
    };
    assert_eq!(dt.kind, teptris::DatetimeKind::Offset);
    assert_eq!(
        (dt.year, dt.month, dt.day, dt.hour, dt.minute, dt.second),
        (1979, 5, 27, 7, 32, 0)
    );
    assert_eq!(dt.offset_seconds, Some(0));

    let nums = doc.get("nums").unwrap().unwrap();
    assert_eq!(
        nums.as_array().unwrap(),
        &[Value::Integer(10), Value::Integer(20), Value::Integer(30)]
    );

    let owner = doc.get("owner").unwrap().unwrap();
    assert_eq!(
        owner.get("name").and_then(Value::as_str),
        Some("ron"),
        "table shape"
    );

    /* the empty (and whitespace-only) path is the root table */
    assert_eq!(doc.get("").unwrap(), Some(doc.to_value().unwrap()));
    assert_eq!(doc.get("  \t ").unwrap(), Some(doc.to_value().unwrap()));
}

#[test]
fn get_quoted_and_escaped_keys() {
    let doc = Document::parse(DOC.as_bytes()).unwrap();
    /* bare keys: spaces are not part of the bare-key alphabet */
    assert_eq!(get_err(&doc, "my key"), ERR_ARG);
    /* quoted components address keys with spaces, dots, quotes */
    assert_eq!(
        doc.get("\"my key\"").unwrap(),
        Some(Value::String("spaced".to_string()))
    );
    assert_eq!(
        doc.get("'my key'").unwrap(),
        Some(Value::String("spaced".to_string()))
    );
    assert_eq!(
        doc.get("\"quote\\\"key\"").unwrap(),
        Some(Value::String("quoted".to_string()))
    );
    assert_eq!(
        doc.get("\"tab\\tkey\"").unwrap(),
        Some(Value::String("tabbed".to_string()))
    );
    assert_eq!(
        doc.get("\"a.b\".inner").unwrap(),
        Some(Value::String("dot".to_string()))
    );
    assert_eq!(
        doc.get("'a.b'.inner").unwrap(),
        Some(Value::String("dot".to_string()))
    );
    /* TOML 1.1 path escapes: \xNN and \uXXXX decode to the same key */
    assert_eq!(
        doc.get("\"\\x41\"").unwrap(),
        Some(Value::String("upper".to_string()))
    );
    assert_eq!(
        doc.get("\"\\u0041\"").unwrap(),
        Some(Value::String("upper".to_string()))
    );
    assert_eq!(
        doc.get("\"\\u00E9\"").unwrap(),
        Some(Value::String("accented".to_string()))
    );
    /* whitespace around components and dots is ignored */
    assert_eq!(
        doc.get(" owner . name ").unwrap(),
        Some(Value::String("ron".to_string()))
    );
}

#[test]
fn get_array_and_aot_indices() {
    let doc = Document::parse(DOC.as_bytes()).unwrap();
    assert_eq!(doc.get("nums.1").unwrap(), Some(Value::Integer(20)));
    assert_eq!(
        doc.get("nums.01").unwrap(),
        Some(Value::Integer(20)),
        "leading zeros are accepted"
    );
    assert_eq!(
        doc.get("items.0.sku").unwrap(),
        Some(Value::String("A".to_string()))
    );
    assert_eq!(
        doc.get("items . 1 . sku").unwrap(),
        Some(Value::String("B".to_string()))
    );
    let first = doc.get("items.0").unwrap().unwrap();
    assert_eq!(first.get("sku").and_then(Value::as_str), Some("A"));

    /* on a table a digit component is a key, not an index */
    assert_eq!(
        doc.get("0").unwrap(),
        Some(Value::String("zero".to_string()))
    );

    /* a quoted component is always a key: key-into-array does not resolve */
    assert_eq!(doc.get("nums.\"0\"").unwrap(), None);
    assert_eq!(doc.get("nums.-1").unwrap(), None);
    /* out-of-range, overflow, scalar and absent all map to Ok(None) */
    assert_eq!(doc.get("nums.3").unwrap(), None);
    assert_eq!(
        doc.get("nums.99999999999999999999999999999999").unwrap(),
        None
    );
    assert_eq!(doc.get("pts.0.x").unwrap(), Some(Value::Integer(1)));
    assert_eq!(doc.get("pts.2.x").unwrap(), None);
    assert_eq!(doc.get("count.0").unwrap(), None);
    assert_eq!(doc.get("count.x").unwrap(), None);
    assert_eq!(doc.get("missing").unwrap(), None);
    assert_eq!(doc.get("owner.missing").unwrap(), None);
    assert_eq!(doc.get("items.9.sku").unwrap(), None);
}

#[test]
fn get_malformed_paths_are_arg_errors() {
    let doc = Document::parse(DOC.as_bytes()).unwrap();
    for path in [
        "a..b",
        ".a",
        "a.",
        "\"unterminated",
        "\"bad\\q\"",
        "\"\\uD800\"",
        "a b",
        "[owner].name",
        "a\nb",
    ] {
        assert_eq!(get_err(&doc, path), ERR_ARG, "path {path:?}");
    }
}

#[test]
fn span_uses_engine_lookup() {
    let src = "top = 1\n\
[a.b]\n\
x = 'v'\n\
[owner]\n\
name = 'x'\n\
[[items]]\n\
sku = \"A\"\n\
[[items]]\n\
sku = \"B\"\n";
    let doc = Document::parse(src.as_bytes()).unwrap();
    let slice = |path: &str| doc.span(path).map(|(s, e)| &src[s..e]);

    assert_eq!(slice("top"), Some("1"));
    assert_eq!(slice("a.b.x"), Some("'v'"));
    assert_eq!(slice("owner.name"), Some("'x'"));
    /* array-indexed paths reach the element's own statement */
    assert_eq!(slice("items.0.sku"), Some("\"A\""));
    assert_eq!(slice("items.1.sku"), Some("\"B\""));

    /* a section path returns its header bytes */
    let spans = doc.sourcemap().unwrap();
    let headers: Vec<_> = spans
        .iter()
        .filter(|s| s.kind == SpanKind::TableArray)
        .collect();
    assert_eq!(
        doc.span("items.0"),
        Some((headers[0].start, headers[0].end))
    );
    assert_eq!(
        doc.span("items.1"),
        Some((headers[1].start, headers[1].end))
    );
    let table_header = spans
        .iter()
        .find(|s| s.kind == SpanKind::Table && s.key.as_deref() == Some("owner"))
        .unwrap();
    assert_eq!(
        doc.span("owner"),
        Some((table_header.start, table_header.end))
    );

    /* nodes without a statement of their own, absent and malformed paths */
    assert_eq!(
        doc.span("a"),
        None,
        "implicit parent table has no statement"
    );
    assert_eq!(doc.span("missing"), None);
    assert_eq!(doc.span(""), None, "the root has no statement");
    assert_eq!(doc.span("a..b"), None);

    /* array elements inside a plain array have no statement */
    let src2 = "pts = [{x = 1}]\nnums = [1, 2]\n";
    let doc2 = Document::parse(src2.as_bytes()).unwrap();
    assert_eq!(doc2.span("pts.0.x"), None);
    assert_eq!(doc2.span("nums.0"), None);
    let (s, e) = doc2.span("nums").expect("nums value span");
    assert_eq!(&src2[s..e], "[1, 2]");
}

#[test]
fn mutators_resolve_paths_through_engine_lookup() {
    let src = "t = [{x = [1]}, {x = [2]}]\n\
[\"a.b\"]\n\
\"quote\\\"key\" = 1\n\
\"my key\" = 2\n";
    let mut doc = Document::parse(src.as_bytes()).unwrap();
    doc.set_value("\"a.b\".\"quote\\\"key\"", "9").unwrap();
    doc.table_remove("\"a.b\"", "my key").unwrap();
    doc.table_set("\"a.b\"", "fresh", "'v'").unwrap();
    let preserved = doc.emit_preserving().unwrap();
    assert_eq!(
        preserved,
        "t = [{x = [1]}, {x = [2]}]\n\
[\"a.b\"]\n\
\"quote\\\"key\" = 9\n\
fresh = 'v'\n"
    );

    /* an index path appends inside an inline array (value re-emits) */
    doc.array_append("t.1.x", "3").unwrap();
    assert_eq!(preserved_line(&doc, "t"), "t = [{x = [1]}, {x = [2, 3]}]");
    let reparsed = Document::parse(doc.emit_preserving().unwrap().as_bytes()).unwrap();
    assert_eq!(
        reparsed.to_toml_string().unwrap(),
        doc.to_toml_string().unwrap()
    );
    assert_eq!(reparsed.to_value().unwrap(), doc.to_value().unwrap());

    /* a quoted component is a key, never an array index (engine grammar) */
    let mut doc2 = Document::parse(b"t = [{x = 1}]\n").unwrap();
    assert_eq!(doc2.set_value("t.\"0\".x", "2").unwrap_err().0, ERR_STATE);
    assert_eq!(doc2.set_value("t..x", "2").unwrap_err().0, ERR_ARG);
    assert_eq!(
        doc2.table_set("t.missing", "k", "1").unwrap_err().0,
        ERR_STATE
    );
}

fn preserved_line(doc: &Document, prefix: &str) -> String {
    doc.emit_preserving()
        .unwrap()
        .lines()
        .find(|l| l.starts_with(prefix))
        .unwrap()
        .to_string()
}
