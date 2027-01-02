//! Idiomatic Rust bindings for [libteptris](https://github.com/leptris/teptris),
//! a pure-C99 TOML 1.1 parser and emitter.
//!
//! ```no_run
//! use teptris::{loads, dump, Value};
//!
//! let v = loads(b"name = \"demo\"\nport = 8080\n").unwrap();
//! assert_eq!(v.get("name").and_then(Value::as_str), Some("demo"));
//! assert_eq!(v.get("port").and_then(Value::as_integer), Some(8080));
//!
//! let toml = dump(&v).unwrap(); // canonical, parse(dump(v)) == v
//! assert!(!toml.is_empty());
//! ```
//!
//! The C library is resolved at link time: set `TEPTRIS_LIB_PATH`
//! (see `build.rs`) or install libteptris on the library path. With
//! the opt-in `vendored` feature the crate instead compiles the
//! checked-in engine snapshot (`vendor/teptris/`) statically and needs
//! no libteptris at all — see [`ENGINE_REV`].
//!
//! Zero-copy note: `teptris_parse` NUL-terminates strings IN the input
//! buffer, so the safe `Document` owns a writable copy of the input
//! for the document's lifetime. (A `&mut [u8]`-borrowing variant is a
//! possible future API; a `&[u8]` borrow would be UB.)

mod ffi;

// teptris#288: the wasm32 shim's malloc/free/realloc route through
// these wrappers over std::alloc. Two growing allocators in one module
// (rustc's dlmalloc + a C-side freelist) would both start at
// __heap_base and corrupt each other, so the C side shares Rust's.
#[cfg(all(target_arch = "wasm32", feature = "wasm"))]
#[no_mangle]
pub extern "C" fn teptris_rust_alloc(size: usize, align: usize) -> *mut u8 {
    unsafe {
        std::alloc::alloc(std::alloc::Layout::from_size_align(size, align).unwrap_unchecked())
    }
}

#[cfg(all(target_arch = "wasm32", feature = "wasm"))]
#[no_mangle]
#[allow(clippy::not_unsafe_ptr_arg_deref)] // C allocator hook: the caller owns ptr's validity
pub extern "C" fn teptris_rust_dealloc(ptr: *mut u8, size: usize, align: usize) {
    unsafe {
        std::alloc::dealloc(
            ptr,
            std::alloc::Layout::from_size_align(size, align).unwrap_unchecked(),
        )
    }
}

#[cfg(all(target_arch = "wasm32", feature = "wasm"))]
#[no_mangle]
#[allow(clippy::not_unsafe_ptr_arg_deref)] // C allocator hook: the caller owns ptr's validity
pub extern "C" fn teptris_rust_realloc(
    ptr: *mut u8,
    old_size: usize,
    align: usize,
    new_size: usize,
) -> *mut u8 {
    unsafe {
        std::alloc::realloc(
            ptr,
            std::alloc::Layout::from_size_align(old_size, align).unwrap_unchecked(),
            new_size,
        )
    }
}

use std::ffi::{CStr, CString};
use std::fmt;
use std::os::raw::c_char;

/// Parse/validation status codes (the stable ABI's `teptris_status`).
pub const TEPTRIS_OK: i32 = 0;
pub const TEPTRIS_ERR_ALLOC: i32 = 1;
pub const TEPTRIS_ERR_SYNTAX: i32 = 2;
pub const TEPTRIS_ERR_SEMANTIC: i32 = 3;
pub const TEPTRIS_ERR_ENCODING: i32 = 4;
pub const TEPTRIS_ERR_DEPTH: i32 = 5;
pub const TEPTRIS_ERR_ARG: i32 = 6;
pub const TEPTRIS_ERR_STATE: i32 = 7;

/// A TOML value in document order. Tables keep insertion order (the
/// TOML semantic); use [`Table::get`] for lookup.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    String(String),
    Integer(i64),
    Float(f64),
    /// A TOML number lexeme emitted verbatim (teptris-rs#127): the
    /// exact numeric passthrough for arbitrary-precision integers and
    /// `BigDecimal` spellings (`"900719925474099312345678901234567890"`,
    /// `"0.15e1"`). Parsing never produces it; [`dump`], [`dump_with`]
    /// and [`Writer`] emit the lexeme after validating it against the
    /// TOML 1.0 number grammar (an invalid lexeme is
    /// `TEPTRIS_ERR_ARG`).
    RawNumber(String),
    Boolean(bool),
    Datetime(Datetime),
    Array(Vec<Value>),
    Table(Table),
}

/// One of the four TOML datetime shapes. Fields unused by the shape
/// are zeroed (matching the C struct contract).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Datetime {
    pub kind: DatetimeKind,
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub nanosecond: u32,
    /// Only `Some` for [`DatetimeKind::Offset`].
    pub offset_seconds: Option<i32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DatetimeKind {
    Offset,
    LocalDateTime,
    Date,
    Time,
}

/// How emitted TOML quotes string values and quoted keys. Bare keys
/// stay bare in both styles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StringStyle {
    /// Literal `'...'` where TOML permits, basic `"..."` with escapes
    /// otherwise — the canonical default.
    #[default]
    Literal,
    /// Basic `"..."` with escapes for every string value and quoted
    /// key, matching Ruby `toml-rb`'s output (`\"`, `\\`, `\b`, `\t`,
    /// `\n`, `\f`, `\r`, and uppercase `\uXXXX` for the other control
    /// bytes).
    Basic,
}

/// How emitted TOML spells floats (teptris-rs#127).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FloatStyle {
    /// Canonical shortest TOML notation (the default): fixed notation
    /// when compact, otherwise scientific without a sign or zero
    /// padding (`1e15`, `1e-05`).
    #[default]
    Terse,
    /// Ruby `Float#inspect` spelling (toml-rb's Float rule): fixed
    /// notation for decimal exponents -4..14 with `.0` on integral
    /// values (`100000000000000.0`, `0.0001`), the digits split when
    /// the decimal point falls inside them (`1600979497362037.2`),
    /// otherwise `d.ddde±NN` with a signed two-or-more-digit exponent
    /// (`1.0e+15`, `1.5e-05`); `nan`/`inf`/`-inf` for non-finite
    /// values.
    Ruby,
}

/// Options for [`dump_with`], [`Document::to_toml_string_with`] and
/// [`Writer::with_options`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EmitOptions {
    /// How string values and quoted keys are spelled (default:
    /// [`StringStyle::Literal`]).
    pub string_style: StringStyle,
    /// How floats are spelled (default: [`FloatStyle::Terse`]).
    pub float_style: FloatStyle,
}

impl EmitOptions {
    /// The Ruby toml-rb output preset: [`StringStyle::Basic`]
    /// double-quoted strings/keys with toml-rb's escapes and
    /// [`FloatStyle::Ruby`] `Float#inspect` floats.
    pub fn toml_rb() -> EmitOptions {
        EmitOptions {
            string_style: StringStyle::Basic,
            float_style: FloatStyle::Ruby,
        }
    }

    fn to_c(self) -> ffi::teptris_emit_options {
        let string_style = match self.string_style {
            StringStyle::Literal => ffi::TEPTRIS_STRING_STYLE_LITERAL,
            StringStyle::Basic => ffi::TEPTRIS_STRING_STYLE_BASIC,
        };
        let float_style = match self.float_style {
            FloatStyle::Terse => ffi::TEPTRIS_FLOAT_STYLE_TERSE,
            FloatStyle::Ruby => ffi::TEPTRIS_FLOAT_STYLE_RUBY,
        };
        ffi::teptris_emit_options {
            string_style,
            float_style,
            _reserved: [0; 2],
        }
    }
}

/// Options for [`loads_with`] and [`Document::parse_with`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LoadOptions {
    /// Strict TOML 1.0 grammar: reject the constructs TOML 1.1
    /// legalized (`\e` and `\xNN` escapes, optional seconds in times,
    /// newlines/comments/trailing commas inside inline tables) so an
    /// accepted document is portable to a TOML 1.0-only parser.
    /// Default false: the permissive TOML 1.1 superset.
    pub strict: bool,
}

impl LoadOptions {
    /// `LoadOptions::strict_toml_1_0(true)`: the strict TOML 1.0
    /// grammar mode (the engine's `TEPTRIS_OPT_STRICT_TOML_1_0`).
    pub fn strict_toml_1_0(strict: bool) -> Self {
        LoadOptions { strict }
    }

    fn to_c(self) -> ffi::teptris_options {
        ffi::teptris_options {
            max_depth: 0,
            flags: if self.strict {
                ffi::TEPTRIS_OPT_STRICT_TOML_1_0
            } else {
                0
            },
            _reserved: [0; 2],
        }
    }
}

/// An insertion-ordered table.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Table {
    entries: Vec<(String, Value)>,
}

impl Table {
    pub fn from_entries(entries: Vec<(String, Value)>) -> Table {
        Table { entries }
    }
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Value)> {
        self.entries.iter().map(|(k, v)| (k.as_str(), v))
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    /// Consumes the table, returning the insertion-ordered entries.
    pub fn into_entries(self) -> Vec<(String, Value)> {
        self.entries
    }
}

impl Value {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_integer(&self) -> Option<i64> {
        match self {
            Value::Integer(i) => Some(*i),
            _ => None,
        }
    }
    pub fn as_float(&self) -> Option<f64> {
        match self {
            Value::Float(f) => Some(*f),
            _ => None,
        }
    }
    /// The lexeme of a [`Value::RawNumber`].
    pub fn as_raw_number(&self) -> Option<&str> {
        match self {
            Value::RawNumber(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_boolean(&self) -> Option<bool> {
        match self {
            Value::Boolean(b) => Some(*b),
            _ => None,
        }
    }
    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Value::Array(a) => Some(a),
            _ => None,
        }
    }
    pub fn as_table(&self) -> Option<&Table> {
        match self {
            Value::Table(t) => Some(t),
            _ => None,
        }
    }
    /// Table lookup convenience: `v.get("k")` on tables, `None` on
    /// every other kind.
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.as_table().and_then(|t| t.get(key))
    }
}

/// Parse failure with position. The message is copied out of the
/// document before it is freed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub status: i32,
    pub message: String,
    pub line: usize,
    pub column: usize,
    /// Byte offset of the offending position into the parse input (the
    /// engine's E5 span). Errors are point events: `start_offset ==
    /// end_offset`.
    pub start_offset: usize,
    /// Byte offset of the error end into the parse input; always equal
    /// to [`ParseError::start_offset`] (point span).
    pub end_offset: usize,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} (line {}, column {})",
            self.message, self.line, self.column
        )
    }
}

impl std::error::Error for ParseError {}

/// What a source-map [`Span`] covers (the engine's `teptris_span_kind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpanKind {
    /// A `key = value` statement.
    KeyValue,
    /// A `[table]` header.
    Table,
    /// A `[[array-of-tables]]` header.
    TableArray,
    /// A comment (full-line or trailing).
    Comment,
}

/// One statement's byte-exact span in a document's source
/// (`Document::sourcemap`, engine issue teptris#250).
///
/// Offsets are UTF-8 byte offsets into the parse input; `line` and
/// `column` are 1-based. `key` is the dotted path text as written (for
/// a key/value line the key text before `=`, for a header the text
/// between the brackets; `None` for a comment). `value_start`/
/// `value_end` are the value bytes for a [`SpanKind::KeyValue`] span
/// and `0` for every other kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub kind: SpanKind,
    /// `[start, end)`: the statement's bytes — key start through value
    /// end for a key/value line, `[` through the closing `]` for a
    /// header, `#` through the line end for a comment.
    pub start: usize,
    pub end: usize,
    /// 1-based line of the statement start.
    pub line: usize,
    /// 1-based column of the statement start.
    pub column: usize,
    /// The dotted path text as written; `None` for comments.
    pub key: Option<String>,
    /// `[key_start, key_end)`: the key/path bytes.
    pub key_start: usize,
    pub key_end: usize,
    /// `[value_start, value_end)`: the value bytes (key/value lines
    /// only; `0..0` otherwise).
    pub value_start: usize,
    pub value_end: usize,
}

/// One confirmed parse error from [`diagnostics`] / [`diagnostics_with`]
/// (engine issue teptris#249): the recovery pass collects every error
/// it can confirm, in source order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub status: i32,
    pub line: usize,
    pub column: usize,
    pub message: String,
    /// `(start, end)` byte offsets into the parse input (the E5 point
    /// span: `start == end`).
    pub span: (usize, usize),
}

unsafe fn span_from_entry(e: &ffi::teptris_span_entry) -> Span {
    let kind = match e.kind {
        ffi::TEPTRIS_SPAN_KEYVALUE => SpanKind::KeyValue,
        ffi::TEPTRIS_SPAN_TABLE => SpanKind::Table,
        ffi::TEPTRIS_SPAN_TABLE_ARRAY => SpanKind::TableArray,
        _ => SpanKind::Comment,
    };
    let key = if e.key.is_null() {
        None
    } else {
        let bytes = std::slice::from_raw_parts(e.key as *const u8, e.key_len);
        Some(String::from_utf8_lossy(bytes).into_owned())
    };
    Span {
        kind,
        start: e.start_offset,
        end: e.end_offset,
        line: e.line,
        column: e.column,
        key,
        key_start: e.key_start,
        key_end: e.key_end,
        value_start: e.value_start,
        value_end: e.value_end,
    }
}

unsafe fn diagnostics_from_error(e: &ffi::teptris_error) -> Diagnostic {
    let message = if e.message.is_null() {
        String::new()
    } else {
        CStr::from_ptr(e.message).to_string_lossy().into_owned()
    };
    Diagnostic {
        status: e.status,
        line: e.line,
        column: e.column,
        message,
        span: (e.start_offset, e.end_offset),
    }
}

/// A non-parse binding failure (allocation, bad argument, state).
pub mod plan;
pub mod schema;
// the toml-crate convention: the entry points sit at the crate root

impl fmt::Display for Datetime {
    /// The TOML forms: `1979-05-27T07:32:00.999999+05:30` for
    /// offset datetimes, `1979-05-27T07:32:00` for local datetimes,
    /// `1979-05-27` for dates, `07:32:00` for times. The fractional
    /// part is emitted only when the nanoseconds are nonzero.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            DatetimeKind::Offset => {
                write!(
                    f,
                    "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
                    self.year, self.month, self.day, self.hour, self.minute, self.second
                )?;
                if self.nanosecond != 0 {
                    write!(f, ".{:09}", self.nanosecond)?;
                }
                let off = self.offset_seconds.unwrap_or(0);
                let sign = if off < 0 { '-' } else { '+' };
                let a = off.abs();
                write!(f, "{}{:02}:{:02}", sign, a / 3600, (a % 3600) / 60)
            }
            DatetimeKind::LocalDateTime => {
                write!(
                    f,
                    "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
                    self.year, self.month, self.day, self.hour, self.minute, self.second
                )?;
                if self.nanosecond != 0 {
                    write!(f, ".{:09}", self.nanosecond)?;
                }
                Ok(())
            }
            DatetimeKind::Date => write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day),
            DatetimeKind::Time => {
                write!(f, "{:02}:{:02}:{:02}", self.hour, self.minute, self.second)
            }
        }
    }
}
pub use plan::{BorrowedKind, Descriptor, PlanResult, PlanRow, PlanRowKind, PlanTable};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Error(pub i32);

#[derive(Clone, Copy)]
enum Mode {
    Toml,
    Json,
    JsonNatural,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        unsafe {
            let msg = ffi::teptris_status_string(self.0);
            let msg = if msg.is_null() {
                "unknown error"
            } else {
                CStr::from_ptr(msg).to_str().unwrap_or("unknown error")
            };
            write!(f, "{msg}")
        }
    }
}

impl std::error::Error for Error {}

/// Error from a streaming [`Writer`]: the engine rejected the operation
/// stream or an argument, or the sink failed to accept written bytes.
#[derive(Debug)]
pub enum WriterError {
    /// The engine rejected the op stream or an argument (status code).
    Engine(Error),
    /// Writing to or flushing the sink failed.
    Io(std::io::Error),
}

impl fmt::Display for WriterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WriterError::Engine(e) => write!(f, "{e}"),
            WriterError::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for WriterError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            WriterError::Engine(e) => Some(e),
            WriterError::Io(e) => Some(e),
        }
    }
}

impl From<Error> for WriterError {
    fn from(e: Error) -> Self {
        WriterError::Engine(e)
    }
}

impl From<std::io::Error> for WriterError {
    fn from(e: std::io::Error) -> Self {
        WriterError::Io(e)
    }
}

fn check(status: i32) -> Result<(), Error> {
    if status == ffi::TEPTRIS_OK {
        Ok(())
    } else {
        Err(Error(status))
    }
}

/// A parsed TOML document. Owns its copy of the input (see the module
/// docs); the tree is freed on drop.
pub struct Document {
    pub(crate) ptr: *mut ffi::teptris_document,
    // Must drop AFTER ptr: views point into it until the free.
    _input: Vec<u8>,
}

// The document pointer is owned exclusively; the engine is thread-safe
// across distinct documents (the concurrency suite covers cross-thread
// document lifetimes).
unsafe impl Send for Document {}

impl Document {
    /// The raw handle for engine entrypoints that take a document
    /// (crate-visible; the schema validator walks it directly).
    pub(crate) fn as_raw_ptr(&self) -> *mut ffi::teptris_document {
        self.ptr
    }

    /// Parse a TOML document. The input is copied into the document.
    pub fn parse(input: &[u8]) -> Result<Document, ParseError> {
        Self::parse_buf(input.to_vec())
    }

    /// Parse a TOML document with explicit load options — e.g.
    /// `LoadOptions::strict_toml_1_0(true)`.
    pub fn parse_with(input: &[u8], opts: &LoadOptions) -> Result<Document, ParseError> {
        Self::parse_buf_with(input.to_vec(), opts)
    }

    /// Parse, taking ownership of a writable buffer without copying.
    /// The buffer is NUL-terminated in place by the engine.
    pub fn parse_buf(mut input: Vec<u8>) -> Result<Document, ParseError> {
        input.push(0);
        unsafe { Self::from_buffer(&mut input, None) }.map(|ptr| Document { ptr, _input: input })
    }

    /// [`Document::parse_with`], taking ownership of a writable buffer
    /// without copying.
    pub fn parse_buf_with(mut input: Vec<u8>, opts: &LoadOptions) -> Result<Document, ParseError> {
        input.push(0);
        unsafe { Self::from_buffer(&mut input, Some(opts)) }
            .map(|ptr| Document { ptr, _input: input })
    }

    /// # Safety
    /// `input` must outlive the returned raw pointer's document.
    unsafe fn from_buffer(
        input: &mut [u8],
        opts: Option<&LoadOptions>,
    ) -> Result<*mut ffi::teptris_document, ParseError> {
        let mut doc: *mut ffi::teptris_document = std::ptr::null_mut();
        let cops = opts.map(|o| o.to_c());
        let cops_ptr = match &cops {
            Some(c) => c as *const ffi::teptris_options,
            None => std::ptr::null(),
        };
        let st = ffi::teptris_parse(
            input.as_ptr() as *const c_char,
            input.len() - 1, // exclude the sentinel
            cops_ptr,
            &mut doc,
        );
        if st != ffi::TEPTRIS_OK {
            let (message, line, column, start_offset, end_offset) = if doc.is_null() {
                ("parse failed".to_string(), 0, 0, 0, 0)
            } else {
                let e = ffi::teptris_document_error(doc);
                (
                    CStr::from_ptr((*e).message).to_string_lossy().into_owned(),
                    (*e).line,
                    (*e).column,
                    (*e).start_offset,
                    (*e).end_offset,
                )
            };
            if !doc.is_null() {
                ffi::teptris_document_free(doc);
            }
            return Err(ParseError {
                status: st,
                message,
                line,
                column,
                start_offset,
                end_offset,
            });
        }
        Ok(doc)
    }

    /// The whole tree as an owned [`Value`] (the root is a table).
    pub fn to_value(&self) -> Result<Value, Error> {
        unsafe { node_to_value(ffi::teptris_document_root(self.ptr)) }
    }

    /// The root table, materialized.
    pub fn root_table(&self) -> Result<Table, Error> {
        match self.to_value()? {
            Value::Table(t) => Ok(t),
            _ => Err(Error(ffi::TEPTRIS_ERR_STATE)),
        }
    }

    /// The value at a TOML key `path` (engine 0.3.42+, teptris#259) as
    /// an owned [`Value`]: `Ok(Some(value))` when the path resolves,
    /// `Ok(None)` when it does not (absent key, out-of-range index,
    /// descending into a scalar), and `Err(Error(TEPTRIS_ERR_ARG))`
    /// when the path itself is malformed.
    ///
    /// The path grammar is the engine's own: dotted components —
    /// bare keys (`a.b`), basic-quoted (`"a.b"`, escapes decoded,
    /// including the TOML 1.1 `\e` / `\xNN` forms) or literal-quoted
    /// (`'k'`) — and a 0-based decimal index into an array or an array
    /// of tables (`items.0.sku`, `arr.2`). Whitespace around
    /// components and dots is ignored; the empty path is the root
    /// table.
    pub fn get(&self, path: &str) -> Result<Option<Value>, Error> {
        unsafe {
            let mut node: *const ffi::teptris_node = std::ptr::null();
            let st = ffi::teptris_document_lookup(
                self.ptr,
                path.as_ptr() as *const c_char,
                path.len(),
                &mut node,
            );
            match st {
                ffi::TEPTRIS_OK => node_to_value(node).map(Some),
                ffi::TEPTRIS_ERR_STATE => Ok(None),
                other => Err(Error(other)),
            }
        }
    }

    /// Canonical TOML (deterministic; parse(emit(d)) == d).
    pub fn to_toml_string(&self) -> Result<String, Error> {
        self.emit_str(Mode::Toml)
    }

    /// Canonical TOML with explicit emit options — e.g.
    /// `EmitOptions { string_style: StringStyle::Basic }` for Ruby
    /// `toml-rb` quoting or `EmitOptions::toml_rb()` for toml-rb
    /// quoting plus `Float#inspect` float spelling.
    pub fn to_toml_string_with(&self, opts: &EmitOptions) -> Result<String, Error> {
        let c = opts.to_c();
        unsafe {
            let mut buf: *mut c_char = std::ptr::null_mut();
            let mut len: usize = 0;
            let st = ffi::teptris_document_emit_ex(self.ptr, &c, &mut buf, &mut len);
            check(st)?;
            emit_buf_to_string(buf, len)
        }
    }

    /// The toml-test wire shape (tagged values) as a JSON string.
    pub fn to_json_string(&self) -> Result<String, Error> {
        self.emit_str(Mode::Json)
    }

    /// Natural JSON (engine 0.3.0) as a string: real numbers,
    /// booleans, RFC 3339 datetime strings; non-finite floats become
    /// null (the documented lossy mapping).
    pub fn to_json_natural_string(&self) -> Result<String, Error> {
        self.emit_str(Mode::JsonNatural)
    }

    fn emit_str(&self, mode: Mode) -> Result<String, Error> {
        unsafe {
            let mut buf: *mut c_char = std::ptr::null_mut();
            let mut len: usize = 0;
            let st = match mode {
                Mode::Toml => ffi::teptris_document_emit(self.ptr, &mut buf, &mut len),
                Mode::Json => ffi::teptris_document_emit_json(self.ptr, &mut buf, &mut len),
                Mode::JsonNatural => {
                    ffi::teptris_document_emit_json_natural(self.ptr, &mut buf, &mut len)
                }
            };
            check(st)?;
            emit_buf_to_string(buf, len)
        }
    }

    fn as_value(&self) -> Value {
        unsafe { node_to_value(ffi::teptris_document_root(self.ptr)).expect("root conversion") }
    }

    /// The byte-exact statement spans of the document's source, in
    /// source order (engine 0.3.40+, teptris#250): one [`Span`] per
    /// key/value line, `[table]` / `[[array-of-tables]]` header, and
    /// comment (full-line or trailing). Built on demand from the
    /// document's source — the parse path is untouched. `None` when the
    /// document has no source (built through the builder) or on
    /// allocation failure.
    pub fn sourcemap(&self) -> Option<Vec<Span>> {
        unsafe {
            let m = ffi::teptris_document_sourcemap(self.ptr);
            if m.is_null() {
                return None;
            }
            let n = ffi::teptris_sourcemap_count(m);
            let mut out = Vec::with_capacity(n);
            for i in 0..n {
                let mut e: ffi::teptris_span_entry = std::mem::zeroed();
                if ffi::teptris_sourcemap_get(m, i, &mut e) != ffi::TEPTRIS_OK {
                    break;
                }
                out.push(span_from_entry(&e));
            }
            ffi::teptris_sourcemap_free(m);
            Some(out)
        }
    }

    /// The source byte range `(start, end)` of the statement that
    /// directly defines the node at `path` (engine 0.3.42+, teptris#259
    /// / teptris#250): the value bytes of a key/value statement, or the
    /// header bytes of a `[table]` / `[[array-of-tables]]` section
    /// (an array-indexed path like `items.0.sku` resolves to its value
    /// span). `None` when `path` does not resolve or the node has no
    /// statement of its own (the root, implicit or dotted tables,
    /// elements inside arrays or inline tables, a builder document).
    /// Use [`Document::sourcemap`] for the full statement list.
    pub fn span(&self, path: &str) -> Option<(usize, usize)> {
        unsafe {
            let node = lookup_node(self.ptr, path).ok()?;
            let mut start: usize = 0;
            let mut end: usize = 0;
            let st = ffi::teptris_document_node_span(self.ptr, node, &mut start, &mut end);
            if st == ffi::TEPTRIS_OK {
                Some((start, end))
            } else {
                None
            }
        }
    }

    /// Make sure the CST is attached before a mutation. The engine
    /// builds the CST on demand at the first preserving emit, and a
    /// removed statement's node is detached from the DOM — a remove
    /// must run while the CST already links the statements. Calling
    /// the preserving emit (and discarding its output) is the public
    /// way to trigger the attach; a builder document (no source) is
    /// left as-is.
    fn ensure_cst(&self) {
        unsafe {
            let mut buf: *mut c_char = std::ptr::null_mut();
            let mut len: usize = 0;
            let _ = ffi::teptris_document_emit_preserving(self.ptr, &mut buf, &mut len);
            if !buf.is_null() {
                libc_free(buf as *mut std::os::raw::c_void);
            }
        }
    }

    /// Format-preserving mutation (engine 0.3.41+, teptris#252):
    /// replace the value at `path` with the TOML value TEXT `text`
    /// (`"42"`, `"\"str\""`, `"2026-01-01"`, `"{a = 1}"`, `"[1, 2]"`).
    /// Only the value's bytes change in [`Document::emit_preserving`];
    /// the node's kind may change. `text` is validated by the engine —
    /// a rejected text is `TEPTRIS_ERR_ARG` and the document is left
    /// exactly as it was; a section (a `[table]` table or a
    /// `[[array-of-tables]]` array) or the root is `TEPTRIS_ERR_ARG`.
    ///
    /// Path syntax is the engine's TOML path grammar (engine 0.3.42+,
    /// teptris#259): dotted components — bare keys (`a.b`), basic
    /// quoted (`"a.b".c`, escapes decoded) or literal quoted
    /// (`'k'.x`) — and a decimal index inside an array or array of
    /// tables (`items.0.x`). Whitespace around components and dots is
    /// ignored; the empty path is the root table.
    pub fn set_value(&mut self, path: &str, text: &str) -> Result<(), Error> {
        unsafe {
            let node = lookup_node(self.ptr, path)?;
            self.ensure_cst();
            check(ffi::teptris_node_set_value(
                self.ptr,
                node,
                text.as_ptr() as *const c_char,
                text.len(),
            ))
        }
    }

    /// Set `key` in the table at `path` (the empty path is the root
    /// table): an existing key's value is replaced (the same contract
    /// as [`Document::set_value`]), an absent key is inserted as a new
    /// statement. An inline table re-emits wholesale with the new
    /// member; a `[section]` table (or the root) gets a `key = value`
    /// line appended after its last own statement. Path syntax as in
    /// [`Document::set_value`].
    pub fn table_set(&mut self, path: &str, key: &str, text: &str) -> Result<(), Error> {
        unsafe {
            let table = lookup_node(self.ptr, path)?;
            self.ensure_cst();
            check(ffi::teptris_node_table_set_value(
                self.ptr,
                table,
                key.as_ptr() as *const c_char,
                key.len(),
                text.as_ptr() as *const c_char,
                text.len(),
            ))
        }
    }

    /// Remove `key` from the table at `path`: the statement's whole
    /// line goes with it (its trailing comment included); the comments
    /// and blank lines around it stay. `TEPTRIS_ERR_STATE` on an
    /// absent key, `TEPTRIS_ERR_ARG` on a key whose value is a section
    /// (and on a path that does not resolve to a table). Path syntax
    /// as in [`Document::set_value`].
    pub fn table_remove(&mut self, path: &str, key: &str) -> Result<(), Error> {
        unsafe {
            let table = lookup_node(self.ptr, path)?;
            self.ensure_cst();
            check(ffi::teptris_node_table_remove(
                self.ptr,
                table,
                key.as_ptr() as *const c_char,
                key.len(),
            ))
        }
    }

    /// Append one element (`text`, a TOML value) to the array at
    /// `path`; the array re-emits in canonical form (comments inside
    /// it do not survive). `TEPTRIS_ERR_ARG` on a
    /// `[[array-of-tables]]` (sections are not appended values) or a
    /// path that is not an array.
    pub fn array_append(&mut self, path: &str, text: &str) -> Result<(), Error> {
        unsafe {
            let array = lookup_node(self.ptr, path)?;
            self.ensure_cst();
            check(ffi::teptris_node_array_append(
                self.ptr,
                array,
                text.as_ptr() as *const c_char,
                text.len(),
            ))
        }
    }

    /// Rename `key` in the table at `table_path` to `new_key`
    /// (engine 0.3.42+, teptris#260), format-preserving: `key` and
    /// `new_key` are decoded key names (the byte name, not its TOML
    /// spelling). The value and the line's other bytes are kept — a
    /// `key = value` line's key text becomes the canonical TOML
    /// spelling of `new_key`, a dotted key line replaces only its last
    /// component, a quoted key whose decoded name is unchanged keeps
    /// its original spelling, and an inline-table member re-emits its
    /// enclosing value wholesale. Renaming to the same decoded name is
    /// a no-op.
    ///
    /// `TEPTRIS_ERR_ARG` on an invalid `new_key` (empty, control bytes
    /// other than tab), a `new_key` that collides with an existing key
    /// of the same table, a `key` whose value is a section (a
    /// non-inline table or an array of tables), or a `table_path`
    /// that resolves to a non-table; `TEPTRIS_ERR_STATE` on an absent
    /// `key` or an unresolved `table_path`. Path syntax as in
    /// [`Document::set_value`].
    pub fn rename_key(&mut self, table_path: &str, key: &str, new_key: &str) -> Result<(), Error> {
        unsafe {
            let table = lookup_node(self.ptr, table_path)?;
            self.ensure_cst();
            check(ffi::teptris_node_table_rename_key(
                self.ptr,
                table,
                key.as_ptr() as *const c_char,
                key.len(),
                new_key.as_ptr() as *const c_char,
                new_key.len(),
            ))
        }
    }

    /// Remove the section at `path` — a `[table]` or an
    /// `[[array-of-tables]]` element, or the `[[..]]` array node
    /// itself (removing every element) — and its whole subtree,
    /// format-preserving (engine 0.3.42+, teptris#260). Every header
    /// and key/value statement of the section's region and its
    /// descendant section regions is dropped whole-line (trailing
    /// comments included); standalone comments and blank lines between
    /// statements stay, and empty implicit ancestor tables created only
    /// by the removed header path are pruned. A builder document is
    /// updated in the DOM only.
    ///
    /// `TEPTRIS_ERR_ARG` on the root, an inline table, a scalar or
    /// non-section node, an implicit parent or dotted-key intermediate
    /// table (no header to remove), or a malformed `path`;
    /// `TEPTRIS_ERR_STATE` on an unresolved `path` (including one
    /// already removed — removal is not idempotent). Path syntax as in
    /// [`Document::set_value`].
    pub fn remove_table(&mut self, path: &str) -> Result<(), Error> {
        unsafe {
            let table = lookup_node(self.ptr, path)?;
            self.ensure_cst();
            check(ffi::teptris_document_table_remove(self.ptr, table))
        }
    }

    /// Emit the document over its own source bytes: every statement a
    /// mutator did not touch is written back byte-for-byte — comments,
    /// blank lines, indentation, spacing around `=`, trailing comments
    /// and CRLF endings included — and only the changed values,
    /// removed lines and inserted keys differ. Idempotent; the output
    /// parses to the same DOM as [`Document::to_toml_string`].
    /// `TEPTRIS_ERR_STATE` when the document has no source (built
    /// through the builder) or when an inserted key has no statement
    /// to anchor to (a table that owns neither a header nor a
    /// statement, e.g. the implicit parent of `[a.b]`).
    pub fn emit_preserving(&self) -> Result<String, Error> {
        unsafe {
            let mut buf: *mut c_char = std::ptr::null_mut();
            let mut len: usize = 0;
            let st = ffi::teptris_document_emit_preserving(self.ptr, &mut buf, &mut len);
            check(st)?;
            emit_buf_to_string(buf, len)
        }
    }
}

/// Resolve a TOML path against the document's root through the
/// engine's path grammar (`teptris_document_lookup`, engine 0.3.42+,
/// teptris#259): bare / basic-quoted / literal-quoted key components
/// and 0-based decimal indices into arrays and arrays of tables. A
/// malformed path is `TEPTRIS_ERR_ARG`; an unresolvable path is
/// `TEPTRIS_ERR_STATE`.
///
/// # Safety
/// `doc` must be a live document pointer.
unsafe fn lookup_node(
    doc: *const ffi::teptris_document,
    path: &str,
) -> Result<*const ffi::teptris_node, Error> {
    let mut node: *const ffi::teptris_node = std::ptr::null();
    let st =
        ffi::teptris_document_lookup(doc, path.as_ptr() as *const c_char, path.len(), &mut node);
    check(st)?;
    Ok(node)
}

impl Drop for Document {
    fn drop(&mut self) {
        unsafe { ffi::teptris_document_free(self.ptr) }
    }
}

unsafe fn node_to_value(node: *const ffi::teptris_node) -> Result<Value, Error> {
    match ffi::teptris_node_kind(node) {
        ffi::TEPTRIS_STRING => {
            let mut v: ffi::teptris_view = std::mem::zeroed();
            check(ffi::teptris_node_string(node, &mut v))?;
            let bytes = std::slice::from_raw_parts(v.ptr as *const u8, v.len);
            // The engine validates the input as UTF-8 (TEPTRIS_ERR_ENCODING)
            // and decodes escapes to UTF-8, so a document string is valid
            // UTF-8 by construction — no lossy re-validation pass.
            Ok(Value::String(String::from_utf8_unchecked(bytes.to_vec())))
        }
        ffi::TEPTRIS_INTEGER => {
            let mut out: i64 = 0;
            check(ffi::teptris_node_integer(node, &mut out))?;
            Ok(Value::Integer(out))
        }
        ffi::TEPTRIS_FLOAT => {
            let mut out: f64 = 0.0;
            check(ffi::teptris_node_float(node, &mut out))?;
            Ok(Value::Float(out))
        }
        ffi::TEPTRIS_BOOLEAN => {
            let mut out: bool = false;
            check(ffi::teptris_node_boolean(node, &mut out))?;
            Ok(Value::Boolean(out))
        }
        ffi::TEPTRIS_DATETIME_OFFSET
        | ffi::TEPTRIS_DATETIME_LOCAL
        | ffi::TEPTRIS_DATE_LOCAL
        | ffi::TEPTRIS_TIME_LOCAL => {
            let mut dt: ffi::teptris_datetime = std::mem::zeroed();
            check(ffi::teptris_node_datetime(node, &mut dt))?;
            let kind = match ffi::teptris_node_kind(node) {
                ffi::TEPTRIS_DATETIME_OFFSET => DatetimeKind::Offset,
                ffi::TEPTRIS_DATETIME_LOCAL => DatetimeKind::LocalDateTime,
                ffi::TEPTRIS_DATE_LOCAL => DatetimeKind::Date,
                _ => DatetimeKind::Time,
            };
            Ok(Value::Datetime(Datetime {
                kind,
                year: dt.year,
                month: dt.month,
                day: dt.day,
                hour: dt.hour,
                minute: dt.minute,
                second: dt.second,
                nanosecond: dt.nanosecond,
                offset_seconds: if kind == DatetimeKind::Offset {
                    Some(dt.offset_seconds)
                } else {
                    None
                },
            }))
        }
        ffi::TEPTRIS_ARRAY => {
            let n = ffi::teptris_node_array_length(node);
            let mut items = Vec::with_capacity(n);
            for i in 0..n {
                items.push(node_to_value(ffi::teptris_node_array_at(node, i))?);
            }
            Ok(Value::Array(items))
        }
        ffi::TEPTRIS_TABLE => {
            let n = ffi::teptris_node_table_length(node);
            let mut entries = Vec::with_capacity(n);
            for i in 0..n {
                let mut key: ffi::teptris_view = std::mem::zeroed();
                let child = ffi::teptris_node_table_at(node, i, &mut key);
                let bytes = std::slice::from_raw_parts(key.ptr as *const u8, key.len);
                // Key views are raw input (or decoded escape output) that the
                // engine has already validated as UTF-8; see the string branch.
                entries.push((
                    String::from_utf8_unchecked(bytes.to_vec()),
                    node_to_value(child)?,
                ));
            }
            Ok(Value::Table(Table { entries }))
        }
        other => Err(Error(other)), // unreachable for valid kinds
    }
}

// The engine allocates the emit buffers with malloc/free — hand them
// back to libc rather than Rust's allocator.
unsafe fn libc_free(p: *mut std::os::raw::c_void) {
    extern "C" {
        fn free(p: *mut std::os::raw::c_void);
    }
    free(p);
}

unsafe fn emit_buf_to_string(buf: *mut c_char, len: usize) -> Result<String, Error> {
    let out = std::slice::from_raw_parts(buf as *const u8, len).to_vec();
    libc_free(buf as *mut std::os::raw::c_void);
    String::from_utf8(out).map_err(|_| Error(ffi::TEPTRIS_ERR_ENCODING))
}

/// Parse a TOML document into an owned [`Value`].
pub fn loads(input: &[u8]) -> Result<Value, ParseError> {
    loads_with(input, &LoadOptions::default())
}

/// Parse a TOML document into an owned [`Value`] with explicit load
/// options — e.g. `LoadOptions::strict_toml_1_0(true)`.
pub fn loads_with(input: &[u8], opts: &LoadOptions) -> Result<Value, ParseError> {
    // The engine NUL-terminates string views in place, so a parse needs a
    // writable copy of the input. Small and medium documents reuse a
    // thread-local buffer instead of allocating a fresh Vec per call; the
    // document is freed before the buffer is handed back to the pool.
    const SCRATCH_MAX: usize = 64 * 1024;
    thread_local! {
        static SCRATCH: std::cell::RefCell<Vec<u8>> =
            const { std::cell::RefCell::new(Vec::new()) };
    }
    if input.len() <= SCRATCH_MAX {
        return SCRATCH.with(|cell| match cell.try_borrow_mut() {
            Ok(mut buf) => {
                buf.clear();
                buf.extend_from_slice(input);
                buf.push(0);
                // `buf` stays borrowed for the whole closure: the document
                // points into it and is dropped before the borrow ends, so
                // the pool never sees a live document.
                let ptr = unsafe { Document::from_buffer(&mut buf[..], Some(opts)) }?;
                let d = Document {
                    ptr,
                    _input: Vec::new(),
                };
                Ok(d.as_value())
            }
            // re-entered on this thread (not reachable today): parse from a
            // private copy so the call stays correct
            Err(_) => Document::parse_with(input, opts).map(|d| d.as_value()),
        });
    }
    Document::parse_with(input, opts).map(|d| d.as_value())
}

/// Parse leniently and collect EVERY confirmed error in source order
/// (engine 0.3.40+, teptris#249): the recovery pass keeps scanning
/// after a failure — statement-level, so one broken statement yields
/// one diagnostic (cascades are suppressed) — and semantic errors
/// (duplicate keys, redefinitions) are collected too. An empty `Vec`
/// means the document is valid. The first diagnostic is exactly the
/// error [`loads`] / [`Document::parse`] returns; those keep raising
/// the first error (the default parse path is untouched).
pub fn diagnostics(input: &[u8]) -> Vec<Diagnostic> {
    diagnostics_with(input, &LoadOptions::default())
}

/// [`diagnostics`] with explicit load options — e.g.
/// `LoadOptions::strict_toml_1_0(true)`.
pub fn diagnostics_with(input: &[u8], opts: &LoadOptions) -> Vec<Diagnostic> {
    unsafe {
        // the engine may NUL-terminate strings in the buffer: hand it
        // a writable copy with the sentinel (the parse_buf contract)
        let mut buf = input.to_vec();
        buf.push(0);
        let c = opts.to_c();
        let mut d: *mut ffi::teptris_diagnostics = std::ptr::null_mut();
        ffi::teptris_parse_diagnostics(buf.as_ptr() as *const c_char, input.len(), &c, &mut d);
        if d.is_null() {
            return Vec::new();
        }
        let n = ffi::teptris_diagnostics_count(d);
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            let e = ffi::teptris_diagnostics_at(d, i);
            if e.is_null() {
                break;
            }
            out.push(diagnostics_from_error(&*e));
        }
        ffi::teptris_diagnostics_free(d);
        out
    }
}

/// Format-preserving edit: rewrite exactly the value bytes of one
/// key = value line; every other byte of the source survives
/// (comments, blank lines, formatting, CRLF endings). `keypath` may
/// carry a `[table]` prefix ("t.x" edits x inside \[t\]); `replacement`
/// is the value's TEXT, validated by the engine by parsing
/// `"k = <replacement>"`. Multiline strings and inline collections
/// splice too (parse-verified); an absent key is
/// [`Error`](`TEPTRIS_ERR_STATE`), a malformed span or replacement is
/// `TEPTRIS_ERR_ARG`. Interior NULs in `keypath`/`replacement` are
/// rejected (the engine strlen's them).
pub fn edit_scalar(src: &str, keypath: &str, replacement: &str) -> Result<String, Error> {
    let ckey = match CString::new(keypath) {
        Ok(k) => k,
        Err(_) => return Err(Error(ffi::TEPTRIS_ERR_ARG)),
    };
    let crep = match CString::new(replacement) {
        Ok(r) => r,
        Err(_) => return Err(Error(ffi::TEPTRIS_ERR_ARG)),
    };
    let mut buf: *mut c_char = std::ptr::null_mut();
    let mut out_len: usize = 0;
    let st = unsafe {
        ffi::teptris_edit_scalar(
            src.as_ptr() as *const c_char,
            src.len(),
            ckey.as_ptr(),
            crep.as_ptr(),
            &mut buf,
            &mut out_len,
        )
    };
    check(st)?;
    let out = unsafe { std::slice::from_raw_parts(buf as *const u8, out_len) };
    let owned = match std::str::from_utf8(out) {
        Ok(s) => s.to_owned(),
        Err(_) => {
            unsafe { libc_free(buf as *mut std::os::raw::c_void) };
            return Err(Error(ffi::TEPTRIS_ERR_ENCODING));
        }
    };
    unsafe { libc_free(buf as *mut std::os::raw::c_void) };
    Ok(owned)
}

// ── fused writer dump (no DOM) ──────────────────────────────────────
//
// The Value walk encodes the engine writer's op-stream (grammar in
// teptris writer.c) and the C writer formats TOML in one pass — no
// builder DOM, no emit walk, the same fused path the py/ts bindings
// ship. TOML forbids keys after a sub-table header, so each table
// walks its scalars before its containers. A key longer than the op
// grammar's 255-byte cap falls back to the builder path.

const W_END: u8 = 0x00;
const W_KEY: u8 = 0x01;
const W_STRING: u8 = 0x02;
const W_INT: u8 = 0x03;
const W_FLOAT: u8 = 0x04;
const W_FALSE: u8 = 0x05;
const W_TRUE: u8 = 0x06;
const W_DATETIME: u8 = 0x07;
const W_BEGIN_TABLE: u8 = 0x08;
const W_BEGIN_ARRAY: u8 = 0x09;
const W_BEGIN_AOT: u8 = 0x0A;
const W_BEGIN_INLINE_TABLE: u8 = 0x0B;
const W_CLOSE: u8 = 0x0C;
const W_EMPTY_TABLE: u8 = 0x0D;
const W_EMPTY_ARRAY: u8 = 0x0E;
/// Raw number lexeme (engine 0.3.45, teptris#289): u32 len + bytes,
/// validated by the engine against the TOML 1.0 number grammar and
/// emitted verbatim.
const W_RAW: u8 = 0x10;

struct OpBuf {
    p: Vec<u8>,
}

impl OpBuf {
    #[inline]
    fn byte(&mut self, c: u8) {
        self.p.push(c);
    }
    /// Reserve once and write the op + payload with raw stores: the
    /// per-op Vec::push/extend_from_slice capacity checks and memcpy
    /// calls are the encoder's whole cost.
    #[inline]
    fn key(&mut self, k: &str) {
        let kb = k.as_bytes();
        self.p.reserve(2 + kb.len());
        unsafe {
            let l = self.p.len();
            let dst = self.p.as_mut_ptr().add(l);
            *dst = W_KEY;
            *dst.add(1) = kb.len() as u8;
            std::ptr::copy_nonoverlapping(kb.as_ptr(), dst.add(2), kb.len());
            self.p.set_len(l + 2 + kb.len());
        }
    }
    #[inline]
    fn scalar(&mut self, v: &Value) -> bool {
        match v {
            Value::String(s) => {
                let b = s.as_bytes();
                self.p.reserve(5 + b.len());
                unsafe {
                    let l = self.p.len();
                    let dst = self.p.as_mut_ptr().add(l);
                    *dst = W_STRING;
                    std::ptr::copy_nonoverlapping(
                        (b.len() as u32).to_le_bytes().as_ptr(),
                        dst.add(1),
                        4,
                    );
                    std::ptr::copy_nonoverlapping(b.as_ptr(), dst.add(5), b.len());
                    self.p.set_len(l + 5 + b.len());
                }
            }
            Value::Integer(i) => {
                self.p.reserve(9);
                unsafe {
                    let l = self.p.len();
                    let dst = self.p.as_mut_ptr().add(l);
                    *dst = W_INT;
                    std::ptr::copy_nonoverlapping(i.to_le_bytes().as_ptr(), dst.add(1), 8);
                    self.p.set_len(l + 9);
                }
            }
            Value::Float(f) => {
                self.p.reserve(9);
                unsafe {
                    let l = self.p.len();
                    let dst = self.p.as_mut_ptr().add(l);
                    *dst = W_FLOAT;
                    std::ptr::copy_nonoverlapping(f.to_le_bytes().as_ptr(), dst.add(1), 8);
                    self.p.set_len(l + 9);
                }
            }
            Value::RawNumber(s) => {
                let b = s.as_bytes();
                self.p.reserve(5 + b.len());
                unsafe {
                    let l = self.p.len();
                    let dst = self.p.as_mut_ptr().add(l);
                    *dst = W_RAW;
                    std::ptr::copy_nonoverlapping(
                        (b.len() as u32).to_le_bytes().as_ptr(),
                        dst.add(1),
                        4,
                    );
                    std::ptr::copy_nonoverlapping(b.as_ptr(), dst.add(5), b.len());
                    self.p.set_len(l + 5 + b.len());
                }
            }
            Value::Boolean(b) => self.p.push(if *b { W_TRUE } else { W_FALSE }),
            Value::Datetime(d) => {
                let kind: u8 = match d.kind {
                    DatetimeKind::Offset => ffi::TEPTRIS_DATETIME_OFFSET as u8,
                    DatetimeKind::LocalDateTime => ffi::TEPTRIS_DATETIME_LOCAL as u8,
                    DatetimeKind::Date => ffi::TEPTRIS_DATE_LOCAL as u8,
                    DatetimeKind::Time => ffi::TEPTRIS_TIME_LOCAL as u8,
                };
                self.p.reserve(27);
                unsafe {
                    let l = self.p.len();
                    let dst = self.p.as_mut_ptr().add(l);
                    *dst = W_DATETIME;
                    *dst.add(1) = kind;
                    std::ptr::copy_nonoverlapping(
                        (d.year as i64).to_le_bytes().as_ptr(),
                        dst.add(2),
                        8,
                    );
                    *dst.add(10) = d.month;
                    *dst.add(11) = d.day;
                    *dst.add(12) = d.hour;
                    *dst.add(13) = d.minute;
                    *dst.add(14) = d.second;
                    std::ptr::copy_nonoverlapping(
                        d.nanosecond.to_le_bytes().as_ptr(),
                        dst.add(15),
                        4,
                    );
                    std::ptr::copy_nonoverlapping(
                        (d.offset_seconds.unwrap_or(0) as i64)
                            .to_le_bytes()
                            .as_ptr(),
                        dst.add(19),
                        8,
                    );
                    self.p.set_len(l + 27);
                }
            }
            _ => return false,
        }
        true
    }
}

/// The op-stream primitives the shared Value walk drives: the fused
/// dump encodes into one [`OpBuf`]; the streaming [`Writer`] appends to
/// its flushable op buffer and pumps it to the sink as it fills. One
/// walk, two sinks — the byte stream (and so the TOML output) is the
/// same for both.
trait OpSink {
    fn op_byte(&mut self, c: u8);
    fn op_key(&mut self, k: &str);
    fn op_scalar(&mut self, v: &Value) -> bool;
}

impl OpSink for OpBuf {
    #[inline]
    fn op_byte(&mut self, c: u8) {
        OpBuf::byte(self, c)
    }
    #[inline]
    fn op_key(&mut self, k: &str) {
        OpBuf::key(self, k)
    }
    #[inline]
    fn op_scalar(&mut self, v: &Value) -> bool {
        OpBuf::scalar(self, v)
    }
}

fn enc_scalar<S: OpSink>(b: &mut S, key: Option<&str>, v: &Value) -> bool {
    if let Some(k) = key {
        if k.len() > 255 {
            return false;
        }
        b.op_key(k);
    }
    b.op_scalar(v)
}

/// A section-level array becomes `[[..]]` when its first element is a
/// table (the builder's nature rule: the first element decides).
fn is_aot(items: &[Value]) -> bool {
    matches!(items.first(), Some(Value::Table(_)))
}

/// Inline territory (inside an inline array or table): everything
/// stays inline, insertion order.
fn enc_inline_value<S: OpSink>(b: &mut S, v: &Value) -> bool {
    match v {
        Value::Table(t) => {
            if t.is_empty() {
                b.op_byte(W_EMPTY_TABLE);
                return true;
            }
            b.op_byte(W_BEGIN_INLINE_TABLE);
            for (k, v) in t.iter() {
                if k.len() > 255 {
                    return false;
                }
                b.op_key(k);
                if !enc_inline_value(b, v) {
                    return false;
                }
            }
            b.op_byte(W_CLOSE);
            true
        }
        Value::Array(items) => {
            if items.is_empty() {
                b.op_byte(W_EMPTY_ARRAY);
                return true;
            }
            b.op_byte(W_BEGIN_ARRAY);
            for el in items {
                if !enc_inline_value(b, el) {
                    return false;
                }
            }
            b.op_byte(W_CLOSE);
            true
        }
        other => b.op_scalar(other),
    }
}

fn enc_inline_array<S: OpSink>(b: &mut S, items: &[Value]) -> bool {
    if items.is_empty() {
        b.op_byte(W_EMPTY_ARRAY);
        return true;
    }
    b.op_byte(W_BEGIN_ARRAY);
    for el in items {
        if !enc_inline_value(b, el) {
            return false;
        }
    }
    b.op_byte(W_CLOSE);
    true
}

/// Pass 1 (non-section entries, insertion order): scalars and inline
/// arrays. Tables and sections are pass 2.
fn enc_table_scalars<S: OpSink>(b: &mut S, t: &Table, has_members: &mut bool) -> bool {
    for (k, v) in t.iter() {
        match v {
            Value::Table(_) => *has_members = true,
            Value::Array(items) => {
                if is_aot(items) {
                    *has_members = true;
                    continue; /* section: members pass */
                }
                if k.len() > 255 {
                    return false;
                }
                b.op_key(k);
                if !enc_inline_array(b, items) {
                    return false;
                }
            }
            other => {
                if !enc_scalar(b, Some(k), other) {
                    return false;
                }
            }
        }
    }
    true
}

/// Pass 2 (sections, insertion order): tables and arrays of tables.
fn enc_table_members<S: OpSink>(b: &mut S, t: &Table) -> bool {
    for (k, v) in t.iter() {
        match v {
            Value::Table(t2) => {
                if k.len() > 255 {
                    return false;
                }
                b.op_key(k);
                b.op_byte(W_BEGIN_TABLE);
                let mut hm = false;
                if !enc_table_scalars(b, t2, &mut hm) || (hm && !enc_table_members(b, t2)) {
                    return false;
                }
                b.op_byte(W_CLOSE);
            }
            Value::Array(items) if is_aot(items) => {
                if !items.iter().all(|x| matches!(x, Value::Table(_))) {
                    return false; /* mixed table-first array: builder-path error */
                }
                if k.len() > 255 {
                    return false;
                }
                b.op_key(k);
                b.op_byte(W_BEGIN_AOT);
                for el in items {
                    if let Value::Table(t2) = el {
                        b.op_byte(W_BEGIN_TABLE);
                        let mut hm = false;
                        if !enc_table_scalars(b, t2, &mut hm) || (hm && !enc_table_members(b, t2)) {
                            return false;
                        }
                        b.op_byte(W_CLOSE);
                    }
                }
                b.op_byte(W_CLOSE);
            }
            _ => {}
        }
    }
    true
}

/// Op-stream buffer capacity kept per thread between [`dump`] calls:
/// small and medium values reuse the buffer, larger ones allocate fresh.
const OPS_KEEP: usize = 256 * 1024;

/// Hand the op buffer back to the thread-local pool, dropping oversized
/// buffers instead of retaining them.
fn keep_ops(ops: &mut Vec<u8>, buf: Vec<u8>) {
    *ops = if buf.capacity() <= OPS_KEEP {
        buf
    } else {
        Vec::new()
    };
}

fn dump_fused(v: &Value, opts: &EmitOptions) -> Option<Result<String, Error>> {
    let root = match v {
        Value::Table(t) => t,
        _ => return None,
    };
    thread_local! {
        static OPS: std::cell::RefCell<Vec<u8>> =
            const { std::cell::RefCell::new(Vec::new()) };
    }
    OPS.with(|cell| match cell.try_borrow_mut() {
        Ok(mut ops) => dump_fused_in(root, opts, &mut ops),
        // re-entered from inside a dump (not reachable today): a private
        // buffer keeps the call correct
        Err(_) => {
            let mut ops = Vec::new();
            dump_fused_in(root, opts, &mut ops)
        }
    })
}

fn dump_fused_in(
    root: &Table,
    opts: &EmitOptions,
    ops: &mut Vec<u8>,
) -> Option<Result<String, Error>> {
    ops.clear();
    if ops.capacity() == 0 {
        ops.reserve(8192);
    }
    let mut b = OpBuf {
        p: std::mem::take(ops),
    };
    let mut hm = false;
    let encoded =
        enc_table_scalars(&mut b, root, &mut hm) && (!hm || enc_table_members(&mut b, root));
    if !encoded {
        keep_ops(ops, b.p);
        return None;
    }
    b.byte(W_END);
    let c_opts = opts.to_c();
    let result = unsafe {
        let w = ffi::teptris_writer_new_ex(&c_opts);
        if w.is_null() {
            Err(Error(ffi::TEPTRIS_ERR_ALLOC))
        } else {
            let mut st = ffi::teptris_writer_feed(w, b.p.as_ptr(), b.p.len());
            let mut buf: *mut c_char = std::ptr::null_mut();
            let mut len: usize = 0;
            if st == ffi::TEPTRIS_OK {
                st = ffi::teptris_writer_finish(w, &mut buf, &mut len);
            }
            ffi::teptris_writer_free(w);
            if st != ffi::TEPTRIS_OK {
                Err(Error(st))
            } else {
                let out = std::slice::from_raw_parts(buf as *const u8, len).to_vec();
                libc_free(buf as *mut std::os::raw::c_void);
                /* the writer emits ASCII syntax around key/value bytes that
                 * came from Rust &str (already valid UTF-8) and \uXXXX escapes,
                 * so the buffer is valid UTF-8 by construction - no re-validation
                 * pass over the whole output */
                Ok(String::from_utf8_unchecked(out))
            }
        }
    };
    keep_ops(ops, b.p);
    Some(result)
}

/// Emit a [`Value`] as canonical TOML. The fused writer path (the
/// engine writer's op-stream, no DOM build) is the default; keys over
/// the op grammar's 255-byte cap fall back to the builder path.
pub fn dump(v: &Value) -> Result<String, Error> {
    dump_with(v, &EmitOptions::default())
}

/// Emit a [`Value`] as TOML with explicit emit options — e.g.
/// `EmitOptions { string_style: StringStyle::Basic }` for Ruby
/// `toml-rb`'s basic double-quoted strings, `FloatStyle::Ruby` for
/// `Float#inspect` floats, or `EmitOptions::toml_rb()` for both. Same
/// fused writer path as [`dump`]; keys over the op grammar's 255-byte
/// cap fall back to the builder path (which cannot carry
/// [`Value::RawNumber`] and refuses it with `TEPTRIS_ERR_ARG`).
pub fn dump_with(v: &Value, opts: &EmitOptions) -> Result<String, Error> {
    if let Some(r) = dump_fused(v, opts) {
        return r;
    }
    let doc = build(v)?;
    doc.to_toml_string_with(opts)
}

/// Flush threshold for the streaming writer's op buffer.
const WRITER_CHUNK: usize = 16 * 1024;

/// Append one `KEY` op.
#[inline]
fn push_key_op(p: &mut Vec<u8>, k: &str) {
    let kb = k.as_bytes();
    p.reserve(2 + kb.len());
    p.push(W_KEY);
    p.push(kb.len() as u8);
    p.extend_from_slice(kb);
}

/// Append a u32-length-prefixed op (`STRING` / `RAW-NUMBER`).
#[inline]
fn push_span_op(p: &mut Vec<u8>, op: u8, b: &[u8]) {
    p.reserve(5 + b.len());
    p.push(op);
    p.extend_from_slice(&(b.len() as u32).to_le_bytes());
    p.extend_from_slice(b);
}

/// Append one `DATETIME` op (kind, year, fields, nanoseconds, offset).
fn push_datetime_op(p: &mut Vec<u8>, d: &Datetime) {
    let kind: u8 = match d.kind {
        DatetimeKind::Offset => ffi::TEPTRIS_DATETIME_OFFSET as u8,
        DatetimeKind::LocalDateTime => ffi::TEPTRIS_DATETIME_LOCAL as u8,
        DatetimeKind::Date => ffi::TEPTRIS_DATE_LOCAL as u8,
        DatetimeKind::Time => ffi::TEPTRIS_TIME_LOCAL as u8,
    };
    p.reserve(27);
    p.push(W_DATETIME);
    p.push(kind);
    p.extend_from_slice(&(d.year as i64).to_le_bytes());
    p.push(d.month);
    p.push(d.day);
    p.push(d.hour);
    p.push(d.minute);
    p.push(d.second);
    p.extend_from_slice(&d.nanosecond.to_le_bytes());
    p.extend_from_slice(&(d.offset_seconds.unwrap_or(0) as i64).to_le_bytes());
}

/// Append one scalar op into a plain op buffer — the [`Writer`] twin of
/// [`OpBuf::scalar`]. Returns false for containers.
fn encode_scalar_into(p: &mut Vec<u8>, v: &Value) -> bool {
    match v {
        Value::String(s) => push_span_op(p, W_STRING, s.as_bytes()),
        Value::RawNumber(s) => push_span_op(p, W_RAW, s.as_bytes()),
        Value::Integer(i) => {
            p.reserve(9);
            p.push(W_INT);
            p.extend_from_slice(&i.to_le_bytes());
        }
        Value::Float(f) => {
            p.reserve(9);
            p.push(W_FLOAT);
            p.extend_from_slice(&f.to_le_bytes());
        }
        Value::Boolean(b) => p.push(if *b { W_TRUE } else { W_FALSE }),
        Value::Datetime(d) => push_datetime_op(p, d),
        _ => return false,
    }
    true
}

/// Streaming TOML writer (teptris-rs#127): an op-stream in, TOML text
/// out to any [`std::io::Write`] sink. For the same [`EmitOptions`] the
/// bytes are identical to [`dump_with`]; the writer feeds its op buffer
/// to the engine and drains the engine's output to the sink as the
/// buffer fills, so a large document is never held in memory whole.
///
/// Drive it either way:
/// * [`Writer::write_table`] / [`Writer::write_value`] stream a whole
///   [`Value`] tree with the serializer's own traversal (scalars and
///   inline arrays first, then nested tables and arrays of tables as
///   sections);
/// * the granular methods mirror the engine writer's op grammar:
///   [`Writer::key`] + [`Writer::string`] / [`Writer::integer`] /
///   [`Writer::float`] / [`Writer::boolean`] / [`Writer::datetime`] /
///   [`Writer::raw_number`] / [`Writer::value`], sections through
///   [`Writer::begin_table`] / [`Writer::end_table`],
///   [`Writer::begin_array_of_tables`] with
///   [`Writer::begin_table_element`] / [`Writer::end_table_element`]
///   and [`Writer::end_array_of_tables`], and inline values through
///   [`Writer::begin_array`] / [`Writer::end_array`] and
///   [`Writer::begin_inline_table`] / [`Writer::end_inline_table`].
///
/// As in the engine writer's contract, within one table every scalar
/// value must be emitted before any nested table or array of tables; a
/// value after a sub-table header is `TEPTRIS_ERR_STATE`. Call
/// [`Writer::finish`] to flush the tail, check that every container was
/// closed and return the sink.
///
/// ```
/// use teptris::{EmitOptions, Value, Writer};
/// let mut w = Writer::with_options(Vec::new(), &EmitOptions::toml_rb()).unwrap();
/// w.begin_table("server").unwrap();
/// w.key("host").unwrap();
/// w.string("localhost").unwrap();
/// w.key("ratio").unwrap();
/// w.float(1e15).unwrap();
/// w.end_table().unwrap();
/// let bytes = w.finish().unwrap();
/// assert_eq!(
///     String::from_utf8(bytes).unwrap(),
///     "[server]\nhost = \"localhost\"\nratio = 1.0e+15\n"
/// );
/// ```
pub struct Writer<W: std::io::Write> {
    sink: Option<W>,
    raw: *mut ffi::teptris_writer,
    ops: Vec<u8>,
    /// Op-buffer flush threshold (`WRITER_CHUNK`; unit tests override
    /// it to exercise chunk boundaries at every op).
    chunk: usize,
    flushes: u64,
    /// First failure, kept until a method surfaces it; after that the
    /// writer stays poisoned with `TEPTRIS_ERR_STATE`.
    err: Option<WriterError>,
}

impl<W: std::io::Write> Writer<W> {
    /// Create a streaming writer over `sink` with the default emit
    /// options (canonical TOML).
    pub fn new(sink: W) -> Result<Writer<W>, Error> {
        Writer::with_options(sink, &EmitOptions::default())
    }

    /// Create a streaming writer over `sink` with explicit emit
    /// options — e.g. `EmitOptions::toml_rb()` for Ruby toml-rb quoting
    /// and float spelling.
    pub fn with_options(sink: W, opts: &EmitOptions) -> Result<Writer<W>, Error> {
        Writer::with_chunk(sink, opts, WRITER_CHUNK)
    }

    fn with_chunk(sink: W, opts: &EmitOptions, chunk: usize) -> Result<Writer<W>, Error> {
        let c = opts.to_c();
        let raw = unsafe { ffi::teptris_writer_new_ex(&c) };
        if raw.is_null() {
            return Err(Error(ffi::TEPTRIS_ERR_ALLOC));
        }
        Ok(Writer {
            sink: Some(sink),
            raw,
            ops: Vec::with_capacity(1024),
            chunk: chunk.max(1),
            flushes: 0,
            err: None,
        })
    }

    /// Surface a stored failure. The first call returns the real
    /// error; every later call reports the engine's sticky
    /// `TEPTRIS_ERR_STATE`.
    fn take_err(&mut self) -> Result<(), WriterError> {
        match self.err.take() {
            Some(e) => {
                self.err = Some(WriterError::Engine(Error(ffi::TEPTRIS_ERR_STATE)));
                Err(e)
            }
            None => Ok(()),
        }
    }

    /// Feed the buffered ops to the engine, drain its output and write
    /// it to the sink; a failure is stored in `err`.
    fn pump(&mut self) {
        if self.err.is_some() || self.ops.is_empty() {
            return;
        }
        self.flushes += 1;
        let st = unsafe { ffi::teptris_writer_feed(self.raw, self.ops.as_ptr(), self.ops.len()) };
        self.ops.clear();
        if st != ffi::TEPTRIS_OK {
            self.err = Some(WriterError::Engine(Error(st)));
            return;
        }
        let mut buf: *mut c_char = std::ptr::null_mut();
        let mut len: usize = 0;
        let st = unsafe { ffi::teptris_writer_drain(self.raw, &mut buf, &mut len) };
        if st != ffi::TEPTRIS_OK {
            if !buf.is_null() {
                unsafe { libc_free(buf as *mut std::os::raw::c_void) };
            }
            self.err = Some(WriterError::Engine(Error(st)));
            return;
        }
        if buf.is_null() || len == 0 {
            if !buf.is_null() {
                unsafe { libc_free(buf as *mut std::os::raw::c_void) };
            }
            return;
        }
        let bytes = unsafe { std::slice::from_raw_parts(buf as *const u8, len) };
        let res = self
            .sink
            .as_mut()
            .expect("sink present until finish")
            .write_all(bytes);
        unsafe { libc_free(buf as *mut std::os::raw::c_void) };
        if let Err(e) = res {
            self.err = Some(WriterError::Io(e));
        }
    }

    #[inline]
    fn maybe_pump(&mut self) {
        if self.ops.len() >= self.chunk {
            self.pump();
        }
    }

    /// Finish an encoded stretch `[mark, …)`: surface a stored failure
    /// first; on an encoding refusal (`false`: a key over the op
    /// grammar's 255-byte cap) roll the ops back when nothing was
    /// flushed yet, or poison the stream when it cannot be rolled back.
    fn finish_enc(&mut self, mark: usize, flushes: u64, ok: bool) -> Result<(), WriterError> {
        if let Some(e) = self.err.take() {
            self.err = Some(WriterError::Engine(Error(ffi::TEPTRIS_ERR_STATE)));
            return Err(e);
        }
        if ok {
            return Ok(());
        }
        if self.flushes == flushes {
            self.ops.truncate(mark);
            return Err(WriterError::Engine(Error(ffi::TEPTRIS_ERR_ARG)));
        }
        self.err = Some(WriterError::Engine(Error(ffi::TEPTRIS_ERR_STATE)));
        Err(WriterError::Engine(Error(ffi::TEPTRIS_ERR_ARG)))
    }

    #[inline]
    fn op_key_checked(&mut self, key: &str) -> Result<(), WriterError> {
        if key.len() > 255 {
            return Err(WriterError::Engine(Error(ffi::TEPTRIS_ERR_ARG)));
        }
        push_key_op(&mut self.ops, key);
        self.maybe_pump();
        Ok(())
    }

    #[inline]
    fn close_op(&mut self) -> Result<(), WriterError> {
        self.take_err()?;
        self.ops.push(W_CLOSE);
        self.maybe_pump();
        self.take_err()
    }

    /// Set the pending key for the next value or section header. A key
    /// longer than 255 bytes (the op grammar's cap) is
    /// `TEPTRIS_ERR_ARG`.
    pub fn key(&mut self, key: &str) -> Result<(), WriterError> {
        self.take_err()?;
        self.op_key_checked(key)?;
        self.take_err()
    }

    /// Emit a string value for the pending key / current array element.
    pub fn string(&mut self, value: &str) -> Result<(), WriterError> {
        self.take_err()?;
        push_span_op(&mut self.ops, W_STRING, value.as_bytes());
        self.maybe_pump();
        self.take_err()
    }

    /// Emit an integer value.
    pub fn integer(&mut self, value: i64) -> Result<(), WriterError> {
        self.take_err()?;
        self.ops.reserve(9);
        self.ops.push(W_INT);
        self.ops.extend_from_slice(&value.to_le_bytes());
        self.maybe_pump();
        self.take_err()
    }

    /// Emit a float value, spelled per the writer's [`FloatStyle`].
    pub fn float(&mut self, value: f64) -> Result<(), WriterError> {
        self.take_err()?;
        self.ops.reserve(9);
        self.ops.push(W_FLOAT);
        self.ops.extend_from_slice(&value.to_le_bytes());
        self.maybe_pump();
        self.take_err()
    }

    /// Emit a boolean value.
    pub fn boolean(&mut self, value: bool) -> Result<(), WriterError> {
        self.take_err()?;
        self.ops.push(if value { W_TRUE } else { W_FALSE });
        self.maybe_pump();
        self.take_err()
    }

    /// Emit a datetime value (offset / local date-time / local date /
    /// local time per `value.kind`).
    pub fn datetime(&mut self, value: &Datetime) -> Result<(), WriterError> {
        self.take_err()?;
        push_datetime_op(&mut self.ops, value);
        self.maybe_pump();
        self.take_err()
    }

    /// Emit a TOML number lexeme verbatim — the exact numeric
    /// passthrough (`Value::RawNumber` on the writer). The engine
    /// validates the lexeme against the TOML 1.0 number grammar when
    /// the buffered ops are fed, so an invalid lexeme is
    /// `TEPTRIS_ERR_ARG` from [`Writer::flush`] or [`Writer::finish`].
    pub fn raw_number(&mut self, lexeme: &str) -> Result<(), WriterError> {
        self.take_err()?;
        push_span_op(&mut self.ops, W_RAW, lexeme.as_bytes());
        self.maybe_pump();
        self.take_err()
    }

    /// Emit a whole [`Value`] in value position: a scalar (including
    /// [`Value::RawNumber`]), an inline array or an inline table.
    pub fn value(&mut self, value: &Value) -> Result<(), WriterError> {
        self.take_err()?;
        let mark = self.ops.len();
        let flushes = self.flushes;
        let ok = enc_inline_value(self, value);
        self.finish_enc(mark, flushes, ok)
    }

    /// Open a `[key]` table section. The enclosing table's scalars must
    /// already be emitted; the section's entries follow until
    /// [`Writer::end_table`].
    pub fn begin_table(&mut self, key: &str) -> Result<(), WriterError> {
        self.take_err()?;
        self.op_key_checked(key)?;
        self.ops.push(W_BEGIN_TABLE);
        self.maybe_pump();
        self.take_err()
    }

    /// Close the innermost table section (or array-of-tables element).
    pub fn end_table(&mut self) -> Result<(), WriterError> {
        self.close_op()
    }

    /// Open a `[[key]]` array-of-tables section; each element is opened
    /// with [`Writer::begin_table_element`] and closed with
    /// [`Writer::end_table`] (or [`Writer::end_table_element`]); the
    /// array itself is closed with [`Writer::end_array_of_tables`].
    pub fn begin_array_of_tables(&mut self, key: &str) -> Result<(), WriterError> {
        self.take_err()?;
        self.op_key_checked(key)?;
        self.ops.push(W_BEGIN_AOT);
        self.maybe_pump();
        self.take_err()
    }

    /// Open one `[[key]]` element of the innermost array of tables.
    pub fn begin_table_element(&mut self) -> Result<(), WriterError> {
        self.take_err()?;
        self.ops.push(W_BEGIN_TABLE);
        self.maybe_pump();
        self.take_err()
    }

    /// Close one array-of-tables element (the same op as
    /// [`Writer::end_table`]).
    pub fn end_table_element(&mut self) -> Result<(), WriterError> {
        self.close_op()
    }

    /// Close the innermost array of tables.
    pub fn end_array_of_tables(&mut self) -> Result<(), WriterError> {
        self.close_op()
    }

    /// Open an inline array value `[` — for the pending key, or as an
    /// element of the enclosing array. Elements are emitted with the
    /// scalar methods / [`Writer::value`]; close with
    /// [`Writer::end_array`].
    pub fn begin_array(&mut self) -> Result<(), WriterError> {
        self.take_err()?;
        self.ops.push(W_BEGIN_ARRAY);
        self.maybe_pump();
        self.take_err()
    }

    /// Close the innermost inline array.
    pub fn end_array(&mut self) -> Result<(), WriterError> {
        self.close_op()
    }

    /// Open an inline table value `{` — for the pending key, or as an
    /// element of the enclosing array. Members are emitted as
    /// [`Writer::key`] + value; close with [`Writer::end_inline_table`].
    pub fn begin_inline_table(&mut self) -> Result<(), WriterError> {
        self.take_err()?;
        self.ops.push(W_BEGIN_INLINE_TABLE);
        self.maybe_pump();
        self.take_err()
    }

    /// Close the innermost inline table.
    pub fn end_inline_table(&mut self) -> Result<(), WriterError> {
        self.close_op()
    }

    /// Stream a table's contents at the current position (normally the
    /// document root) with the serializer's own traversal: scalar
    /// values and inline arrays first, then nested tables and arrays
    /// of tables as sections. For the same options the output is
    /// byte-identical to [`dump_with`]; the op buffer flushes to the
    /// sink as it fills. A key over the op grammar's 255-byte cap is
    /// `TEPTRIS_ERR_ARG` (the op is rolled back when nothing was fed
    /// yet; [`dump_with`] instead falls back to the DOM builder path,
    /// which has no such cap).
    pub fn write_table(&mut self, table: &Table) -> Result<(), WriterError> {
        self.take_err()?;
        let mark = self.ops.len();
        let flushes = self.flushes;
        let mut hm = false;
        let ok = enc_table_scalars(self, table, &mut hm) && (!hm || enc_table_members(self, table));
        self.finish_enc(mark, flushes, ok)
    }

    /// Stream a root [`Value`]: a [`Value::Table`] through
    /// [`Writer::write_table`], any other value as one inline value in
    /// value position (the engine rejects a keyless root value with
    /// `TEPTRIS_ERR_ARG`, matching [`dump`]).
    pub fn write_value(&mut self, value: &Value) -> Result<(), WriterError> {
        match value {
            Value::Table(t) => self.write_table(t),
            other => self.value(other),
        }
    }

    /// Feed the buffered ops to the engine and write its output so far
    /// to the sink. Does not end the document.
    pub fn flush(&mut self) -> Result<(), WriterError> {
        self.take_err()?;
        self.pump();
        self.take_err()
    }

    /// End the document: flush the buffered ops, verify that every
    /// container was closed, write the tail and flush the sink, then
    /// return it.
    pub fn finish(mut self) -> Result<W, WriterError> {
        self.take_err()?;
        self.ops.push(W_END);
        self.pump();
        self.take_err()?;
        let mut buf: *mut c_char = std::ptr::null_mut();
        let mut len: usize = 0;
        let st = unsafe { ffi::teptris_writer_finish(self.raw, &mut buf, &mut len) };
        if st != ffi::TEPTRIS_OK {
            if !buf.is_null() {
                unsafe { libc_free(buf as *mut std::os::raw::c_void) };
            }
            return Err(WriterError::Engine(Error(st)));
        }
        if !buf.is_null() {
            let res = if len > 0 {
                let bytes = unsafe { std::slice::from_raw_parts(buf as *const u8, len) };
                self.sink
                    .as_mut()
                    .expect("sink present until finish")
                    .write_all(bytes)
            } else {
                Ok(())
            };
            unsafe { libc_free(buf as *mut std::os::raw::c_void) };
            res.map_err(WriterError::Io)?;
        }
        let mut sink = self.sink.take().expect("sink present until finish");
        sink.flush().map_err(WriterError::Io)?;
        Ok(sink)
    }
}

impl<W: std::io::Write> Drop for Writer<W> {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe { ffi::teptris_writer_free(self.raw) };
            self.raw = std::ptr::null_mut();
        }
    }
}

impl<W: std::io::Write> OpSink for Writer<W> {
    #[inline]
    fn op_byte(&mut self, c: u8) {
        if self.err.is_some() {
            return;
        }
        self.ops.push(c);
        if self.ops.len() >= self.chunk {
            self.pump();
        }
    }
    #[inline]
    fn op_key(&mut self, k: &str) {
        if self.err.is_some() {
            return;
        }
        push_key_op(&mut self.ops, k);
        if self.ops.len() >= self.chunk {
            self.pump();
        }
    }
    #[inline]
    fn op_scalar(&mut self, v: &Value) -> bool {
        if self.err.is_some() {
            /* poisoned mid-walk: keep the walk quiet; finish_enc
             * surfaces the stored error */
            return true;
        }
        if !encode_scalar_into(&mut self.ops, v) {
            return false;
        }
        if self.ops.len() >= self.chunk {
            self.pump();
        }
        true
    }
}

/// Emit a [`Value`] as the toml-test conformance JSON (tagged values).
pub fn dump_json(v: &Value) -> Result<String, Error> {
    let doc = build(v)?;
    doc.to_json_string()
}

/// Emit a [`Value`] as natural JSON (engine 0.3.0): real numbers,
/// booleans, RFC 3339 datetime strings, non-finite floats as null —
/// the JSON a host wants, straight into any JSON parser.
pub fn dump_json_natural(v: &Value) -> Result<String, Error> {
    let doc = build(v)?;
    doc.to_json_natural_string()
}

fn build(v: &Value) -> Result<Document, Error> {
    unsafe {
        let b = ffi::teptris_builder_new();
        let mut doc: *mut ffi::teptris_document = std::ptr::null_mut();
        // The root table is IMPLICIT: its entries attach directly to
        // the builder; opening a keyed table with a NULL key at the
        // root is TEPTRIS_ERR_ARG.
        let r = match v {
            Value::Table(t) => {
                let mut r = Ok(());
                for (k, child) in t.iter() {
                    r = build_value(b, Some(k), child);
                    if r.is_err() {
                        break;
                    }
                }
                r
            }
            other => build_value(b, None, other),
        }
        .and_then(|_| {
            let st = ffi::teptris_builder_finish(b, &mut doc);
            check(st).map(|_| ())
        });
        if r.is_err() && !doc.is_null() {
            ffi::teptris_document_free(doc);
            doc = std::ptr::null_mut();
        }
        if doc.is_null() {
            ffi::teptris_builder_free(b);
            return Err(r.unwrap_err());
        }
        // ownership transferred; the builder is consumed by finish
        let input = Vec::new(); // documents built this way own no input
        Ok(Document {
            ptr: doc,
            _input: input,
        })
    }
}

unsafe fn build_value(
    b: *mut ffi::teptris_builder,
    key: Option<&str>,
    v: &Value,
) -> Result<(), Error> {
    // The builder API takes (key, key_len) and copies by length — no
    // NUL termination is read, so the key goes across as the &str's
    // own bytes (no per-key CString allocation).
    let (kp, kl) = match key {
        Some(k) => (k.as_ptr() as *const c_char, k.len()),
        None => (std::ptr::null(), 0),
    };
    match v {
        Value::String(s) => check(ffi::teptris_builder_put_string(
            b,
            kp,
            kl,
            s.as_ptr() as *const c_char,
            s.len(),
        )),
        Value::Integer(i) => check(ffi::teptris_builder_put_integer(b, kp, kl, *i)),
        Value::Float(f) => check(ffi::teptris_builder_put_float(b, kp, kl, *f)),
        // The DOM builder has no raw-number node: RawNumber rides the
        // fused op-stream writer only (see Value::RawNumber).
        Value::RawNumber(_) => Err(Error(ffi::TEPTRIS_ERR_ARG)),
        Value::Boolean(b2) => check(ffi::teptris_builder_put_boolean(b, kp, kl, *b2)),
        Value::Datetime(dt) => {
            let mut cdt: ffi::teptris_datetime = std::mem::zeroed();
            cdt.year = dt.year;
            cdt.month = dt.month;
            cdt.day = dt.day;
            cdt.hour = dt.hour;
            cdt.minute = dt.minute;
            cdt.second = dt.second;
            cdt.nanosecond = dt.nanosecond;
            cdt.offset_seconds = dt.offset_seconds.unwrap_or(0);
            let kind = match dt.kind {
                DatetimeKind::Offset => ffi::TEPTRIS_DATETIME_OFFSET,
                DatetimeKind::LocalDateTime => ffi::TEPTRIS_DATETIME_LOCAL,
                DatetimeKind::Date => ffi::TEPTRIS_DATE_LOCAL,
                DatetimeKind::Time => ffi::TEPTRIS_TIME_LOCAL,
            };
            check(ffi::teptris_builder_put_datetime(b, kp, kl, kind, &cdt))
        }
        Value::Array(items) => {
            check(ffi::teptris_builder_open_array(b, kp, kl))?;
            for item in items {
                build_value(b, None, item)?;
            }
            check(ffi::teptris_builder_close(b))
        }
        Value::Table(t) => {
            // NULL key inside an open array = element of that array
            // (array-of-tables); a keyed call requires a table current
            check(ffi::teptris_builder_open_table(b, kp, kl))?;
            for (k2, v2) in t.iter() {
                build_value(b, Some(k2), v2)?;
            }
            check(ffi::teptris_builder_close(b))
        }
    }
}

/// The linked engine's version string.
pub fn engine_version() -> &'static str {
    unsafe {
        let v = ffi::teptris_version_string();
        CStr::from_ptr(v).to_str().unwrap_or("unknown")
    }
}

/// The engine revision the vendored snapshot was cut from, as recorded
/// in `vendor/teptris/ENGINE_REF` (teptris-rs#99) — e.g.
/// `refs/tags/v0.3.42 (fbefd9c…)` for the pinned release plus commit.
///
/// `Some` under the `vendored` feature and under `wasm` on wasm32
/// (both compile the snapshot). Without either, the crate links
/// whatever libteptris the build machine provides (`TEPTRIS_LIB_PATH`
/// or the system search path), and the build script honestly reports
/// that it does not know the revision. Cross-check it against
/// [`engine_version()`] — the snapshot and the compiled engine must
/// always agree (pinned by build.rs).
pub const ENGINE_REV: Option<&'static str> = option_env!("TEPTRIS_ENGINE_REV");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builder_document_has_no_sourcemap_and_cannot_emit_preserving() {
        let doc = build(&Value::Table(Table::from_entries(vec![(
            "n".to_string(),
            Value::Integer(7),
        )])))
        .unwrap();
        assert!(doc.sourcemap().is_none());
        assert!(doc.span("n").is_none());
        match doc.emit_preserving() {
            Err(e) => assert_eq!(e.0, ffi::TEPTRIS_ERR_STATE),
            Ok(_) => panic!("expected ERR_STATE"),
        }
    }

    /// A tree touching every op kind: scalars, raw numbers, Ruby-style
    /// floats, inline arrays/tables, sections, arrays of tables, empty
    /// containers and a quoted key.
    fn rich_value() -> Value {
        let dt = Value::Datetime(Datetime {
            kind: DatetimeKind::Offset,
            year: 2024,
            month: 1,
            day: 1,
            hour: 12,
            minute: 0,
            second: 0,
            nanosecond: 500_000_000,
            offset_seconds: Some(8 * 3600),
        });
        let row = |n: &str| {
            Value::Table(Table::from_entries(vec![(
                "n".to_string(),
                Value::String(n.to_string()),
            )]))
        };
        Value::Table(Table::from_entries(vec![
            (
                "title".to_string(),
                Value::String("a \"quoted\" line\nwith\ttabs".to_string()),
            ),
            ("ratio".to_string(), Value::Float(1e15)),
            ("tiny".to_string(), Value::Float(1e-5)),
            ("neg_zero".to_string(), Value::Float(-0.0)),
            (
                "big".to_string(),
                Value::RawNumber("900719925474099312345678901234567890".to_string()),
            ),
            ("dec".to_string(), Value::RawNumber("0.15e1".to_string())),
            ("flag".to_string(), Value::Boolean(true)),
            ("when".to_string(), dt),
            (
                "arr".to_string(),
                Value::Array(vec![
                    Value::Integer(1),
                    Value::Float(2.5e-7),
                    Value::String("x".to_string()),
                    Value::Array(vec![]),
                    Value::Table(Table::from_entries(vec![(
                        "k".to_string(),
                        Value::String("v".to_string()),
                    )])),
                ]),
            ),
            ("empty_table".to_string(), Value::Table(Table::default())),
            (
                "names".to_string(),
                Value::Array(vec![
                    row("first"),
                    Value::Table(Table::from_entries(vec![
                        ("n".to_string(), Value::String("second".to_string())),
                        ("raw".to_string(), Value::RawNumber("0.12345e3".to_string())),
                    ])),
                ]),
            ),
            (
                "nested".to_string(),
                Value::Table(Table::from_entries(vec![
                    ("x".to_string(), Value::Integer(7)),
                    (
                        "deep".to_string(),
                        Value::Table(Table::from_entries(vec![
                            ("y".to_string(), Value::Float(1e100)),
                            ("z".to_string(), Value::String("last".to_string())),
                        ])),
                    ),
                ])),
            ),
            (
                "weird key".to_string(),
                Value::String("quoted key".to_string()),
            ),
        ]))
    }

    #[test]
    fn writer_chunk_boundaries_match_dump_with() {
        let v = rich_value();
        for opts in [EmitOptions::default(), EmitOptions::toml_rb()] {
            let expected = dump_with(&v, &opts).unwrap();
            for chunk in [1usize, 2, 3, 5, 8, 13, 64, 4096] {
                let mut w = Writer::with_chunk(Vec::new(), &opts, chunk).unwrap();
                w.write_value(&v).unwrap();
                let out = w.finish().unwrap();
                assert_eq!(
                    String::from_utf8(out).unwrap(),
                    expected,
                    "chunk threshold {chunk}"
                );
            }
            // an explicit flush mid-stream must not change the bytes
            let mut w = Writer::with_chunk(Vec::new(), &opts, 7).unwrap();
            w.write_value(&v).unwrap();
            w.flush().unwrap();
            let out = w.finish().unwrap();
            assert_eq!(String::from_utf8(out).unwrap(), expected);
        }
    }
}
