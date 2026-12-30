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

fn assert_round_trip(doc: &Document, preserved: &str) {
    let reparsed = Document::parse(preserved.as_bytes()).unwrap();
    assert_eq!(
        reparsed.to_toml_string().unwrap(),
        doc.to_toml_string().unwrap(),
        "the preserving emit parses to the mutated DOM's canonical TOML"
    );
    assert_eq!(
        reparsed.to_value().unwrap(),
        doc.to_value().unwrap(),
        "the preserving emit parses to the mutated DOM"
    );
    assert_eq!(
        doc.emit_preserving().unwrap(),
        preserved,
        "the preserving emitter is idempotent"
    );
}

#[test]
fn rename_key_round_trips() {
    let src = "# top\na = 1  # keep\n[t]\nx = 2\ny = 3\n";
    let mut doc = Document::parse(src.as_bytes()).unwrap();
    doc.rename_key("", "a", "b").unwrap();
    doc.rename_key("t", "x", "z").unwrap();
    doc.rename_key("t", "y", "my key").unwrap();
    let preserved = doc.emit_preserving().unwrap();
    assert_eq!(
        preserved,
        "# top\nb = 1  # keep\n[t]\nz = 2\n'my key' = 3\n"
    );
    assert_round_trip(&doc, &preserved);
    assert_eq!(
        doc.get("t.z").unwrap(),
        Some(Value::Integer(2)),
        "the DOM key moved"
    );
    assert_eq!(doc.get("t.x").unwrap(), None);

    /* a dotted key line replaces only its last component */
    let mut doc2 = Document::parse("[d]\na.b = 1  # c\n".as_bytes()).unwrap();
    doc2.rename_key("d.a", "b", "c").unwrap();
    let preserved2 = doc2.emit_preserving().unwrap();
    assert_eq!(preserved2, "[d]\na.c = 1  # c\n");
    assert_round_trip(&doc2, &preserved2);

    /* same decoded name on a quoted key is a no-op that keeps the spelling */
    let mut doc3 = Document::parse("[t]\n\"k\" = 1\n".as_bytes()).unwrap();
    doc3.rename_key("t", "k", "k").unwrap();
    assert_eq!(doc3.emit_preserving().unwrap(), "[t]\n\"k\" = 1\n");

    /* renaming a quoted key to a bare-able name spells it bare */
    doc3.rename_key("t", "k", "m").unwrap();
    assert_eq!(doc3.emit_preserving().unwrap(), "[t]\nm = 1\n");

    /* an inline-table member re-emits its enclosing value */
    let mut doc4 = Document::parse("t = { a = 1, b = 2 }  # keep\nz = 0\n".as_bytes()).unwrap();
    doc4.rename_key("t", "a", "c").unwrap();
    let preserved4 = doc4.emit_preserving().unwrap();
    assert_eq!(preserved4, "t = {c = 1, b = 2}  # keep\nz = 0\n");
    assert_round_trip(&doc4, &preserved4);
    assert_eq!(
        doc4.get("t.c").unwrap(),
        Some(Value::Integer(1)),
        "inline table member renamed"
    );

    /* a freshly inserted key re-emits under its new name */
    let mut doc5 = Document::parse("a = 1\n".as_bytes()).unwrap();
    doc5.table_set("", "x", "2").unwrap();
    doc5.rename_key("", "x", "y").unwrap();
    assert_eq!(doc5.emit_preserving().unwrap(), "a = 1\ny = 2\n");
}

#[test]
fn rename_key_rejections() {
    let src = "top = 1\n[t]\nx = 1\ny = 2\n[t.sub]\ns = 1\n";
    let mut doc = Document::parse(src.as_bytes()).unwrap();
    /* invalid new_key */
    assert_eq!(err_code(doc.rename_key("t", "x", "")), ERR_ARG);
    assert_eq!(err_code(doc.rename_key("t", "x", "bad\u{0001}")), ERR_ARG);
    /* collision with an existing key of the same table */
    assert_eq!(err_code(doc.rename_key("t", "x", "y")), ERR_ARG);
    /* a section value is structure, not a key */
    assert_eq!(err_code(doc.rename_key("t", "sub", "other")), ERR_ARG);
    /* absent key */
    assert_eq!(err_code(doc.rename_key("t", "nope", "z")), ERR_STATE);
    /* unresolved / malformed / non-table table_path */
    assert_eq!(err_code(doc.rename_key("missing", "x", "z")), ERR_STATE);
    assert_eq!(err_code(doc.rename_key("t..x", "x", "z")), ERR_ARG);
    assert_eq!(err_code(doc.rename_key("top", "x", "z")), ERR_ARG);
    assert_eq!(err_code(doc.rename_key("t.x", "x", "z")), ERR_ARG);

    /* every rejection left the document untouched */
    assert_eq!(doc.emit_preserving().unwrap(), src);
}

#[test]
fn remove_table_round_trips() {
    let src = "# before\ntop = 1\n\n[t]  # header comment\nx = 1\n[t.sub]\ny = 2\n\n[u]\nz = 3\n";
    let mut doc = Document::parse(src.as_bytes()).unwrap();
    doc.remove_table("t").unwrap();
    let preserved = doc.emit_preserving().unwrap();
    assert_eq!(preserved, "# before\ntop = 1\n\n\n[u]\nz = 3\n");
    assert_round_trip(&doc, &preserved);
    assert_eq!(doc.get("t").unwrap(), None);
    assert_eq!(doc.get("u.z").unwrap(), Some(Value::Integer(3)));
    /* removal is not idempotent: the path no longer resolves */
    assert_eq!(err_code(doc.remove_table("t")), ERR_STATE);

    /* a sub-table alone */
    let mut doc2 = Document::parse(src.as_bytes()).unwrap();
    doc2.remove_table("t.sub").unwrap();
    let preserved2 = doc2.emit_preserving().unwrap();
    assert_eq!(
        preserved2,
        "# before\ntop = 1\n\n[t]  # header comment\nx = 1\n\n[u]\nz = 3\n"
    );
    assert_round_trip(&doc2, &preserved2);

    /* standalone comments and blank lines inside the region stay */
    let mut doc3 =
        Document::parse("[t]\na = 1\n# inside\n\nb = 2\n[u]\nc = 3\n".as_bytes()).unwrap();
    doc3.remove_table("t").unwrap();
    let preserved3 = doc3.emit_preserving().unwrap();
    assert_eq!(preserved3, "# inside\n\n[u]\nc = 3\n");
    assert_round_trip(&doc3, &preserved3);
}

#[test]
fn remove_table_array_of_tables() {
    let aot = "[[items]]\nsku = \"A\"\n[[items]]\nsku = \"B\"\n";

    let mut doc = Document::parse(aot.as_bytes()).unwrap();
    doc.remove_table("items.1").unwrap();
    let preserved = doc.emit_preserving().unwrap();
    assert_eq!(preserved, "[[items]]\nsku = \"A\"\n");
    assert_round_trip(&doc, &preserved);
    assert_eq!(
        doc.get("items")
            .unwrap()
            .and_then(|v| v.as_array().map(|a| a.len())),
        Some(1)
    );

    /* the whole [[..]] array node removes every element */
    let mut doc2 = Document::parse(aot.as_bytes()).unwrap();
    doc2.remove_table("items").unwrap();
    let preserved2 = doc2.emit_preserving().unwrap();
    assert_eq!(preserved2, "");
    assert_round_trip(&doc2, &preserved2);

    /* removing the last element drops the zero-element array entry */
    let mut doc3 = Document::parse("[[items]]\nx = 1\n".as_bytes()).unwrap();
    doc3.remove_table("items.0").unwrap();
    let preserved3 = doc3.emit_preserving().unwrap();
    assert_eq!(preserved3, "");
    assert_round_trip(&doc3, &preserved3);
    assert_eq!(doc3.to_toml_string().unwrap(), "");
}

#[test]
fn remove_table_rejections() {
    let src = "top = 1\ninline = { a = 1 }\n[t]\nx = 1\n[d]\na.b = 1\n[a.b]\nz = 1\n";
    let mut doc = Document::parse(src.as_bytes()).unwrap();
    /* root, scalar, inline table */
    assert_eq!(err_code(doc.remove_table("")), ERR_ARG);
    assert_eq!(err_code(doc.remove_table("top")), ERR_ARG);
    assert_eq!(err_code(doc.remove_table("inline")), ERR_ARG);
    /* implicit parent and dotted-key intermediate: no header to remove */
    assert_eq!(err_code(doc.remove_table("a")), ERR_ARG);
    assert_eq!(err_code(doc.remove_table("d.a")), ERR_ARG);
    /* absent and malformed paths */
    assert_eq!(err_code(doc.remove_table("missing")), ERR_STATE);
    assert_eq!(err_code(doc.remove_table("d..a")), ERR_ARG);

    assert_eq!(doc.emit_preserving().unwrap(), src);
}
