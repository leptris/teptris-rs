//! CST format-preserving edits (teptris#252): parse -> edit -> emit
//! with every untouched byte kept, over `Document`'s mutation methods.

use teptris::{Document, Error, Value};

const ERR_STATE: i32 = teptris::TEPTRIS_ERR_STATE;
const ERR_ARG: i32 = teptris::TEPTRIS_ERR_ARG;

fn err_code(r: Result<(), Error>) -> i32 {
    match r {
        Err(e) => e.0,
        Ok(()) => panic!("expected an error"),
    }
}

const KITCHEN_SINK: &str = r#"# top comment

title = "demo"   # trailing
  indented = 1

# before header
[owner]  # header comment
name = 'x'
bio = """
line one

line two"""  # after multiline
[items]
nums = [ 1, 2, # array comment
  3,
]
nested = { a = 1,   b = [ 1, { c = 2 } ] }
[[tools]]
x = { k = 1 }  # inline

[[tools]]
x = { k = 2 }

# tail comment
"#;

#[test]
fn round_trip_is_byte_identical() {
    let doc = Document::parse(KITCHEN_SINK.as_bytes()).unwrap();
    assert_eq!(doc.emit_preserving().unwrap(), KITCHEN_SINK);
    /* idempotent */
    assert_eq!(doc.emit_preserving().unwrap(), KITCHEN_SINK);
}

#[test]
fn crlf_and_missing_final_newline_round_trip() {
    let crlf = "# c\r\na = 1  # t\r\n\r\n[t]\r\nb = 2\r\n";
    let doc = Document::parse(crlf.as_bytes()).unwrap();
    assert_eq!(doc.emit_preserving().unwrap(), crlf);

    let no_nl = "a = 1\n[t]\nb = 2";
    let doc2 = Document::parse(no_nl.as_bytes()).unwrap();
    assert_eq!(doc2.emit_preserving().unwrap(), no_nl);
}

#[test]
fn replaced_value_keeps_the_lines_other_bytes() {
    let src = "# header\nversion = \"1.2.3\"   # trailing\nport = 8080\n";
    let mut doc = Document::parse(src.as_bytes()).unwrap();
    doc.set_value("version", "\"2.0.0\"").unwrap();
    doc.set_value("port", "\"eighty\"").unwrap();
    assert_eq!(
        doc.emit_preserving().unwrap(),
        "# header\nversion = '2.0.0'   # trailing\nport = 'eighty'\n"
    );
    /* the DOM moved with the bytes */
    let v = doc.to_value().unwrap();
    assert_eq!(
        v.get("port").and_then(Value::as_str),
        Some("eighty"),
        "the canonical DOM sees the mutation"
    );
}

#[test]
fn replaced_value_inside_sections_and_dotted_keys() {
    let src = "[t]\nx = 1  # keep\n[t.sub]\ny = 'a'\n[d]\na.b = 1\n";
    let mut doc = Document::parse(src.as_bytes()).unwrap();
    doc.set_value("t.x", "2").unwrap();
    doc.set_value("t.sub.y", "'zz'").unwrap();
    doc.set_value("d.a.b", "5").unwrap();
    assert_eq!(
        doc.emit_preserving().unwrap(),
        "[t]\nx = 2  # keep\n[t.sub]\ny = 'zz'\n[d]\na.b = 5\n"
    );
}

#[test]
fn quoted_path_components_resolve() {
    /* a quoted key path component (spaces and dots inside the quotes) */
    let src = "[t]\n\"my key\" = 1\n";
    let mut doc = Document::parse(src.as_bytes()).unwrap();
    doc.set_value("t.\"my key\"", "2").unwrap();
    assert_eq!(doc.emit_preserving().unwrap(), "[t]\n\"my key\" = 2\n");

    let src = "[\"t.1\"]\n'k' = 'v'\n";
    let mut doc = Document::parse(src.as_bytes()).unwrap();
    doc.set_value("\"t.1\".'k'", "\"z\"").unwrap();
    assert_eq!(doc.emit_preserving().unwrap(), "[\"t.1\"]\n'k' = 'z'\n");
}

#[test]
fn multiline_and_inline_collection_targets() {
    let mut doc =
        Document::parse("m = \"\"\"\nline one\nline two\n\"\"\"  # keep\nz = 9\n".as_bytes())
            .unwrap();
    doc.set_value("m", "\"new\"").unwrap();
    assert_eq!(doc.emit_preserving().unwrap(), "m = 'new'  # keep\nz = 9\n");

    let mut doc2 = Document::parse("t = {a = 1, b = \"x\"}  # c\nz = 0\n".as_bytes()).unwrap();
    doc2.set_value("t", "{a = 2, b = \"y\"}").unwrap();
    assert_eq!(
        doc2.emit_preserving().unwrap(),
        "t = {a = 2, b = 'y'}  # c\nz = 0\n"
    );

    /* a single-line replacement for a multi-line array */
    let mut doc3 = Document::parse("arr = [\n  1,\n  2,\n]\nz = 0\n".as_bytes()).unwrap();
    doc3.set_value("arr", "[3, 4]").unwrap();
    assert_eq!(doc3.emit_preserving().unwrap(), "arr = [3, 4]\nz = 0\n");
}

#[test]
fn edit_inside_an_inline_table_reemits_the_value() {
    let src = "t = { a = 1, b = 2 }  # keep\nz = 0\n";
    let mut doc = Document::parse(src.as_bytes()).unwrap();
    doc.set_value("t.a", "9").unwrap();
    assert_eq!(
        doc.emit_preserving().unwrap(),
        "t = {a = 9, b = 2}  # keep\nz = 0\n"
    );

    /* two levels down: an inline table inside an array (numeric path
     * component indexes the array) */
    let mut doc2 = Document::parse("t = [ {x = 1}, {x = 2} ]\nz = 0\n".as_bytes()).unwrap();
    doc2.set_value("t.1.x", "7").unwrap();
    assert_eq!(
        doc2.emit_preserving().unwrap(),
        "t = [{x = 1}, {x = 7}]\nz = 0\n"
    );
}

#[test]
fn inserted_keys_land_after_the_owners_last_statement() {
    let src = "# hdr\na = 1\n\n[t]\nx = 1\n\n# between\n[u]\n\n[v]\n";
    let mut doc = Document::parse(src.as_bytes()).unwrap();
    /* root: after its last own statement */
    doc.table_set("", "b", "2").unwrap();
    /* [t]: after x */
    doc.table_set("t", "y", "'s'").unwrap();
    /* [v]: no statement of its own — right after the header */
    doc.table_set("v", "k", "{inner = true}").unwrap();
    assert_eq!(
        doc.emit_preserving().unwrap(),
        "# hdr\na = 1\nb = 2\n\n[t]\nx = 1\ny = 's'\n\n# between\n[u]\n\n[v]\nk = {inner = true}\n"
    );
}

#[test]
fn inserted_key_anchors() {
    /* root without a statement: before the first header (comments
     * above it kept) */
    {
        let mut doc = Document::parse("# c\n[t]\nx = 1\n".as_bytes()).unwrap();
        doc.table_set("", "r", "1").unwrap();
        assert_eq!(doc.emit_preserving().unwrap(), "# c\nr = 1\n[t]\nx = 1\n");
    }
    /* dotted key: the fresh line repeats the written prefix */
    {
        let mut doc = Document::parse("[d]\na.b = 1\n\n[z]\n".as_bytes()).unwrap();
        doc.table_set("d.a", "c", "2").unwrap();
        assert_eq!(
            doc.emit_preserving().unwrap(),
            "[d]\na.b = 1\na.c = 2\n\n[z]\n"
        );
    }
    /* a quoted key is spelled quoted; a bare one bare */
    {
        let mut doc = Document::parse("[t]\nx = 1\n".as_bytes()).unwrap();
        doc.table_set("t", "my key", "1").unwrap();
        doc.table_set("t", "plain", "'v'").unwrap();
        assert_eq!(
            doc.emit_preserving().unwrap(),
            "[t]\nx = 1\n'my key' = 1\nplain = 'v'\n"
        );
    }
    /* the last [[element]] of an array of tables (index path) */
    {
        let mut doc = Document::parse("[[items]]\nx = 1\n[[items]]\nx = 2\n".as_bytes()).unwrap();
        doc.table_set("items.1", "y", "3").unwrap();
        assert_eq!(
            doc.emit_preserving().unwrap(),
            "[[items]]\nx = 1\n[[items]]\nx = 2\ny = 3\n"
        );
    }
    /* a source without its final newline gets one before the new line */
    {
        let mut doc = Document::parse(b"a = 1").unwrap();
        doc.table_set("", "b", "2").unwrap();
        assert_eq!(doc.emit_preserving().unwrap(), "a = 1\nb = 2\n");
    }
    /* CRLF documents keep CRLF on the fresh lines */
    {
        let mut doc = Document::parse("a = 1\r\n[t]\r\n".as_bytes()).unwrap();
        doc.table_set("", "b", "2").unwrap();
        doc.table_set("t", "k", "3").unwrap();
        assert_eq!(
            doc.emit_preserving().unwrap(),
            "a = 1\r\nb = 2\r\n[t]\r\nk = 3\r\n"
        );
    }
    /* replacing through the table setter hits the existing statement */
    {
        let mut doc = Document::parse("a = 1  # c\n".as_bytes()).unwrap();
        doc.table_set("", "a", "2").unwrap();
        assert_eq!(doc.emit_preserving().unwrap(), "a = 2  # c\n");
    }
}

#[test]
fn removed_key_drops_exactly_its_line() {
    let src = "# before\na = 1  # trailing\n\nb = 2\nc = 3\n";
    let mut doc = Document::parse(src.as_bytes()).unwrap();
    doc.table_remove("", "b").unwrap();
    assert_eq!(
        doc.emit_preserving().unwrap(),
        "# before\na = 1  # trailing\n\nc = 3\n"
    );

    /* an inline member: the whole value re-emits */
    let mut doc2 = Document::parse("t = { a = 1, b = 2 }\nz = 0\n".as_bytes()).unwrap();
    doc2.table_remove("t", "a").unwrap();
    assert_eq!(doc2.emit_preserving().unwrap(), "t = {b = 2}\nz = 0\n");

    /* a dotted key line */
    let mut doc3 = Document::parse("[d]\na.b = 1\nz = 0\n".as_bytes()).unwrap();
    doc3.table_remove("d.a", "b").unwrap();
    assert_eq!(doc3.emit_preserving().unwrap(), "[d]\nz = 0\n");

    /* a removed last statement and an inserted key: the new line takes
     * the removed one's place */
    let mut doc4 = Document::parse("a = 1\nb = 2\n".as_bytes()).unwrap();
    doc4.table_remove("", "b").unwrap();
    doc4.table_set("", "c", "3").unwrap();
    assert_eq!(doc4.emit_preserving().unwrap(), "a = 1\nc = 3\n");
}

#[test]
fn appended_array_element() {
    let mut doc = Document::parse("arr = [1, 2]  # keep\nz = 0\n".as_bytes()).unwrap();
    doc.array_append("arr", "3").unwrap();
    assert_eq!(
        doc.emit_preserving().unwrap(),
        "arr = [1, 2, 3]  # keep\nz = 0\n"
    );

    /* a multi-line array is re-emitted wholesale (its inner comments
     * do not survive — documented) */
    let mut doc2 = Document::parse("arr = [\n  1, # one\n  2,\n]\n".as_bytes()).unwrap();
    doc2.array_append("arr", "'x'").unwrap();
    assert_eq!(doc2.emit_preserving().unwrap(), "arr = [1, 2, 'x']\n");
}

#[test]
fn preserved_output_parses_to_the_mutated_dom() {
    let src = "# hdr\na = 1  # c\n\n[t]\nx = { k = 1 }\narr = [1, 2]\n";
    let mut doc = Document::parse(src.as_bytes()).unwrap();
    doc.set_value("a", "\"s\"").unwrap();
    doc.set_value("t.x.k", "9").unwrap();
    doc.array_append("t.arr", "3").unwrap();
    doc.table_set("t", "new", "'v'").unwrap();
    let preserved = doc.emit_preserving().unwrap();
    assert_eq!(
        preserved,
        "# hdr\na = 's'  # c\n\n[t]\nx = {k = 9}\narr = [1, 2, 3]\nnew = 'v'\n"
    );

    /* semantic identity: parse(preserved) canonical == mutated canonical */
    let reparsed = Document::parse(preserved.as_bytes()).unwrap();
    assert_eq!(
        reparsed.to_toml_string().unwrap(),
        doc.to_toml_string().unwrap()
    );
    assert_eq!(reparsed.to_value().unwrap(), doc.to_value().unwrap());
    assert_eq!(
        doc.emit_preserving().unwrap(),
        preserved,
        "the preserving emitter is idempotent"
    );
}

#[test]
fn rejections() {
    let src = "top = 1\n[t]\nx = 1\narr = [1]\n[[items]]\na = 1\n";
    let mut doc = Document::parse(src.as_bytes()).unwrap();

    /* text that is not exactly one TOML value */
    assert_eq!(err_code(doc.set_value("t.x", "1 2")), ERR_ARG);
    assert_eq!(err_code(doc.set_value("t.x", "1 # c")), ERR_ARG);
    assert_eq!(err_code(doc.set_value("t.x", "[1,")), ERR_ARG);
    assert_eq!(err_code(doc.table_set("t", "k", "=")), ERR_ARG);
    /* wrong-kind targets */
    assert_eq!(err_code(doc.array_append("t.x", "1")), ERR_ARG);
    assert_eq!(err_code(doc.table_remove("t.x", "x")), ERR_ARG);
    /* sections are structure: not replaceable, removable or appendable */
    assert_eq!(err_code(doc.set_value("", "1")), ERR_ARG);
    assert_eq!(err_code(doc.set_value("t", "1")), ERR_ARG);
    assert_eq!(err_code(doc.table_remove("", "t")), ERR_ARG);
    assert_eq!(err_code(doc.array_append("items", "{a = 2}")), ERR_ARG);
    /* an absent key */
    assert_eq!(err_code(doc.table_remove("t", "nope")), ERR_STATE);
    /* an unresolvable path */
    assert_eq!(err_code(doc.set_value("missing.key", "1")), ERR_STATE);
    assert_eq!(err_code(doc.set_value("t.arr.5", "1")), ERR_STATE);
    assert_eq!(err_code(doc.set_value("t..x", "1")), ERR_ARG);
    assert_eq!(err_code(doc.set_value("t.", "1")), ERR_ARG);
    assert_eq!(err_code(doc.set_value(".t", "1")), ERR_ARG);

    /* a rejected mutation leaves the document untouched: the value is
     * still readable, the root still valid, the bytes unchanged */
    let v = doc.to_value().unwrap();
    assert_eq!(
        v.get("t")
            .and_then(|t| t.get("x"))
            .and_then(Value::as_integer),
        Some(1)
    );
    assert_eq!(doc.emit_preserving().unwrap(), src);

    /* a key inserted into a table that owns neither a header nor a
     * statement (the implicit parent of [a.b]) has no anchor */
    let mut doc2 = Document::parse("[a.b]\nx = 1\n".as_bytes()).unwrap();
    doc2.table_set("a", "c", "1").unwrap();
    assert_eq!(doc2.emit_preserving().unwrap_err().0, ERR_STATE);
}
