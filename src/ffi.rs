//! Raw FFI declarations mirroring the public header
//! (`src/include/teptris/teptris.h`). Hand-maintained like the Python
//! and Ruby mirrors — the integration tests keep the surface in check.
//!
//! Strings and keys handed out by document accessors are views into
//! the document's own copy of the input and live until
//! `teptris_document_free`.

#![allow(non_camel_case_types)]
// The mirror declares the full public contract, not just what the
// wrappers currently use — unused decls are intentional.
#![allow(dead_code)]

use std::os::raw::{c_char, c_int, c_void};

pub type TeptrisStatus = c_int;

pub const TEPTRIS_OK: c_int = 0;
pub const TEPTRIS_ERR_ALLOC: c_int = 1;
pub const TEPTRIS_ERR_SYNTAX: c_int = 2;
pub const TEPTRIS_ERR_SEMANTIC: c_int = 3;
pub const TEPTRIS_ERR_ENCODING: c_int = 4;
pub const TEPTRIS_ERR_DEPTH: c_int = 5;
pub const TEPTRIS_ERR_ARG: c_int = 6;
pub const TEPTRIS_ERR_STATE: c_int = 7;

pub type TeptrisKind = c_int;
pub const TEPTRIS_STRING: c_int = 0;
pub const TEPTRIS_INTEGER: c_int = 1;
pub const TEPTRIS_FLOAT: c_int = 2;
pub const TEPTRIS_BOOLEAN: c_int = 3;
pub const TEPTRIS_DATETIME_OFFSET: c_int = 4;
pub const TEPTRIS_DATETIME_LOCAL: c_int = 5;
pub const TEPTRIS_DATE_LOCAL: c_int = 6;
pub const TEPTRIS_TIME_LOCAL: c_int = 7;
pub const TEPTRIS_ARRAY: c_int = 8;
pub const TEPTRIS_TABLE: c_int = 9;

/* Opaque handles. */
#[repr(C)]
pub struct teptris_document {
    _private: [u8; 0],
}
#[repr(C)]
pub struct teptris_node {
    _private: [u8; 0],
}
#[repr(C)]
pub struct teptris_builder {
    _private: [u8; 0],
}
#[repr(C)]
pub struct teptris_writer {
    _private: [u8; 0],
}
#[repr(C)]
pub struct teptris_sourcemap {
    _private: [u8; 0],
}
#[repr(C)]
pub struct teptris_diagnostics {
    _private: [u8; 0],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct teptris_view {
    pub ptr: *const c_char,
    pub len: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct teptris_datetime {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub nanosecond: u32,
    pub offset_seconds: i32,
}

#[repr(C)]
pub struct teptris_error {
    pub status: TeptrisStatus,
    pub line: usize,
    pub column: usize,
    pub message: *const c_char,
    /* E5 machine-readable span: byte offsets into the parse input
     * (point events: start_offset == end_offset). Appended fields. */
    pub start_offset: usize,
    pub end_offset: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct teptris_options {
    pub max_depth: u32,
    pub flags: u32,
    pub _reserved: [u32; 2],
}

pub const TEPTRIS_OPT_STRICT_TOML_1_0: u32 = 1;
/* Parse with the concrete syntax tree attached (engine 0.3.41,
 * teptris#252). Without it teptris_document_emit_preserving still
 * works: it builds the CST from the document's source on first use. */
pub const TEPTRIS_OPT_CST: u32 = 2;

pub type TeptrisStringStyle = c_int;
pub const TEPTRIS_STRING_STYLE_LITERAL: c_int = 0;
pub const TEPTRIS_STRING_STYLE_BASIC: c_int = 1;

pub type TeptrisFloatStyle = c_int;
pub const TEPTRIS_FLOAT_STYLE_TERSE: c_int = 0;
pub const TEPTRIS_FLOAT_STYLE_RUBY: c_int = 1;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct teptris_emit_options {
    pub string_style: TeptrisStringStyle,
    pub float_style: TeptrisFloatStyle,
    pub _reserved: [u32; 2],
}

#[repr(C)]
pub struct teptris_plan {
    _private: [u8; 0],
}
#[repr(C)]
pub struct teptris_plan_result {
    _private: [u8; 0],
}

pub const TEPTRIS_PLAN_ABI_VERSION: u32 = 1;
pub const TEPTRIS_PLAN_SCALAR: u8 = 1;
pub const TEPTRIS_PLAN_COLLECTION: u8 = 2;
pub const TEPTRIS_PLAN_NESTED: u8 = 3;
pub const TEPTRIS_PLAN_RAW: u8 = 4;

#[repr(C)]
pub struct teptris_plan_row {
    pub name: *const c_char,
    pub kind: u8,
    pub sub: u32,
}

#[repr(C)]
pub struct teptris_plan_spec {
    pub abi_version: u32,
    pub plan_count: u32,
    pub plans: *const teptris_plan_row,
    pub plan_first_row: *const u32,
}

extern "C" {
    pub fn teptris_parse(
        data: *const c_char,
        len: usize,
        opts: *const teptris_options,
        out: *mut *mut teptris_document,
    ) -> TeptrisStatus;

    pub fn teptris_document_free(doc: *mut teptris_document);
    pub fn teptris_document_error(doc: *const teptris_document) -> *const teptris_error;
    pub fn teptris_document_root(doc: *const teptris_document) -> *const teptris_node;

    pub fn teptris_node_kind(node: *const teptris_node) -> TeptrisKind;
    pub fn teptris_node_string(node: *const teptris_node, out: *mut teptris_view) -> TeptrisStatus;
    pub fn teptris_node_integer(node: *const teptris_node, out: *mut i64) -> TeptrisStatus;
    pub fn teptris_node_float(node: *const teptris_node, out: *mut f64) -> TeptrisStatus;
    pub fn teptris_node_boolean(node: *const teptris_node, out: *mut bool) -> TeptrisStatus;
    pub fn teptris_node_datetime(
        node: *const teptris_node,
        out: *mut teptris_datetime,
    ) -> TeptrisStatus;

    pub fn teptris_node_array_length(node: *const teptris_node) -> usize;
    pub fn teptris_node_array_at(node: *const teptris_node, index: usize) -> *const teptris_node;
    pub fn teptris_node_table_length(node: *const teptris_node) -> usize;
    pub fn teptris_node_table_at(
        node: *const teptris_node,
        index: usize,
        key_out: *mut teptris_view,
    ) -> *const teptris_node;
    pub fn teptris_node_table_get(
        node: *const teptris_node,
        key: *const c_char,
        key_len: usize,
    ) -> *const teptris_node;

    pub fn teptris_document_emit(
        doc: *const teptris_document,
        buf: *mut *mut c_char,
        len: *mut usize,
    ) -> TeptrisStatus;
    pub fn teptris_document_emit_ex(
        doc: *const teptris_document,
        opts: *const teptris_emit_options,
        buf: *mut *mut c_char,
        len: *mut usize,
    ) -> TeptrisStatus;
    pub fn teptris_document_emit_json(
        doc: *const teptris_document,
        buf: *mut *mut c_char,
        len: *mut usize,
    ) -> TeptrisStatus;
    pub fn teptris_document_emit_json_natural(
        doc: *const teptris_document,
        buf: *mut *mut c_char,
        len: *mut usize,
    ) -> TeptrisStatus;

    pub fn teptris_plan_build(
        spec: *const teptris_plan_spec,
        status: *mut TeptrisStatus,
    ) -> *mut teptris_plan;
    pub fn teptris_plan_free(plan: *mut teptris_plan);
    pub fn teptris_plan_walk(
        plan: *const teptris_plan,
        node: *const teptris_node,
        status: *mut TeptrisStatus,
    ) -> *mut teptris_plan_result;
    pub fn teptris_plan_result_free(result: *mut teptris_plan_result);
    pub fn teptris_plan_row_count(plan: *const teptris_plan, plan_idx: u32) -> u32;
    pub fn teptris_plan_row_kind_at(plan: *const teptris_plan, plan_idx: u32, row: u32) -> u8;
    pub fn teptris_plan_row_sub_at(plan: *const teptris_plan, plan_idx: u32, row: u32) -> u32;
    pub fn teptris_plan_row_name_at(
        plan: *const teptris_plan,
        plan_idx: u32,
        row: u32,
    ) -> *const c_char;
    pub fn teptris_plan_result_kind_at(result: *const teptris_plan_result, row: u32) -> u8;
    pub fn teptris_plan_result_value_kind_at(result: *const teptris_plan_result, row: u32) -> u8;
    pub fn teptris_plan_result_string_at(
        result: *const teptris_plan_result,
        row: u32,
        out: *mut teptris_view,
    ) -> TeptrisStatus;
    pub fn teptris_plan_result_integer_at(
        result: *const teptris_plan_result,
        row: u32,
        out: *mut i64,
    ) -> TeptrisStatus;
    pub fn teptris_plan_result_float_at(
        result: *const teptris_plan_result,
        row: u32,
        out: *mut f64,
    ) -> TeptrisStatus;
    pub fn teptris_plan_result_boolean_at(
        result: *const teptris_plan_result,
        row: u32,
        out: *mut bool,
    ) -> TeptrisStatus;
    pub fn teptris_plan_result_datetime_at(
        result: *const teptris_plan_result,
        row: u32,
        out: *mut teptris_datetime,
    ) -> TeptrisStatus;
    pub fn teptris_plan_result_array_len_at(result: *const teptris_plan_result, row: u32) -> u32;
    pub fn teptris_plan_result_array_kind_at(
        result: *const teptris_plan_result,
        row: u32,
        i: u32,
    ) -> u8;
    pub fn teptris_plan_result_array_value_kind_at(
        result: *const teptris_plan_result,
        row: u32,
        i: u32,
    ) -> u8;
    pub fn teptris_plan_result_array_string_at(
        result: *const teptris_plan_result,
        row: u32,
        i: u32,
        out: *mut teptris_view,
    ) -> TeptrisStatus;
    pub fn teptris_plan_result_array_integer_at(
        result: *const teptris_plan_result,
        row: u32,
        i: u32,
        out: *mut i64,
    ) -> TeptrisStatus;
    pub fn teptris_plan_result_array_float_at(
        result: *const teptris_plan_result,
        row: u32,
        i: u32,
        out: *mut f64,
    ) -> TeptrisStatus;
    pub fn teptris_plan_result_array_boolean_at(
        result: *const teptris_plan_result,
        row: u32,
        i: u32,
        out: *mut bool,
    ) -> TeptrisStatus;
    pub fn teptris_plan_result_array_datetime_at(
        result: *const teptris_plan_result,
        row: u32,
        i: u32,
        out: *mut teptris_datetime,
    ) -> TeptrisStatus;
    pub fn teptris_plan_result_row_view(
        result: *const teptris_plan_result,
        row: u32,
    ) -> *const teptris_plan_result;
    pub fn teptris_plan_result_array_entry_at(
        result: *const teptris_plan_result,
        row: u32,
        i: u32,
    ) -> *const teptris_plan_result;
    pub fn teptris_plan_result_view_free(view: *const teptris_plan_result);
    pub fn teptris_plan_result_raw_at(
        result: *const teptris_plan_result,
        row: u32,
    ) -> *const teptris_node;

    pub fn teptris_document_flatten(
        doc: *const teptris_document,
        buf: *mut *mut u8,
        len: *mut usize,
    ) -> TeptrisStatus;
    pub fn teptris_flatten_free(buf: *mut c_void);

    pub fn teptris_edit_scalar(
        src: *const c_char,
        len: usize,
        keypath: *const c_char,
        replacement: *const c_char,
        buf: *mut *mut c_char,
        out_len: *mut usize,
    ) -> TeptrisStatus;

    pub fn teptris_status_string(status: TeptrisStatus) -> *const c_char;
    pub fn teptris_version_string() -> *const c_char;

    pub fn teptris_builder_new() -> *mut teptris_builder;
    pub fn teptris_builder_free(b: *mut teptris_builder);
    pub fn teptris_builder_put_string(
        b: *mut teptris_builder,
        key: *const c_char,
        key_len: usize,
        val: *const c_char,
        val_len: usize,
    ) -> TeptrisStatus;
    pub fn teptris_builder_put_integer(
        b: *mut teptris_builder,
        key: *const c_char,
        key_len: usize,
        v: i64,
    ) -> TeptrisStatus;
    pub fn teptris_builder_put_float(
        b: *mut teptris_builder,
        key: *const c_char,
        key_len: usize,
        v: f64,
    ) -> TeptrisStatus;
    pub fn teptris_builder_put_boolean(
        b: *mut teptris_builder,
        key: *const c_char,
        key_len: usize,
        v: bool,
    ) -> TeptrisStatus;
    pub fn teptris_builder_put_datetime(
        b: *mut teptris_builder,
        key: *const c_char,
        key_len: usize,
        kind: TeptrisKind,
        dt: *const teptris_datetime,
    ) -> TeptrisStatus;
    pub fn teptris_builder_open_table(
        b: *mut teptris_builder,
        key: *const c_char,
        key_len: usize,
    ) -> TeptrisStatus;
    pub fn teptris_builder_open_array(
        b: *mut teptris_builder,
        key: *const c_char,
        key_len: usize,
    ) -> TeptrisStatus;
    pub fn teptris_builder_open_inline_array(
        b: *mut teptris_builder,
        key: *const c_char,
        key_len: usize,
    ) -> TeptrisStatus;
    pub fn teptris_builder_close(b: *mut teptris_builder) -> TeptrisStatus;
    pub fn teptris_builder_finish(
        b: *mut teptris_builder,
        out: *mut *mut teptris_document,
    ) -> TeptrisStatus;

    pub fn teptris_writer_new() -> *mut teptris_writer;
    pub fn teptris_writer_new_ex(opts: *const teptris_emit_options) -> *mut teptris_writer;
    pub fn teptris_writer_free(w: *mut teptris_writer);
    pub fn teptris_writer_feed(w: *mut teptris_writer, ops: *const u8, len: usize)
        -> TeptrisStatus;
    pub fn teptris_writer_drain(
        w: *mut teptris_writer,
        buf: *mut *mut c_char,
        len: *mut usize,
    ) -> TeptrisStatus;
    pub fn teptris_writer_finish(
        w: *mut teptris_writer,
        buf: *mut *mut c_char,
        len: *mut usize,
    ) -> TeptrisStatus;
}

/* --- schema validation (teptris/schema.h, engine 0.3.20) --- */

#[repr(C)]
pub struct teptris_schema {
    _unused: [u8; 0],
}

extern "C" {
    pub fn teptris_schema_compile(
        json: *const c_char,
        len: usize,
        out: *mut *mut teptris_schema,
        diag_buf: *mut *mut c_char,
        diag_len: *mut usize,
    ) -> TeptrisStatus;
    pub fn teptris_diag_free(buf: *mut c_char);
    pub fn teptris_schema_validate(
        sch: *const teptris_schema,
        toml: *const c_char,
        len: usize,
        buf: *mut *mut c_char,
        out_len: *mut usize,
    ) -> TeptrisStatus;
    pub fn teptris_schema_validate_doc(
        sch: *const teptris_schema,
        doc: *const teptris_document,
        buf: *mut *mut c_char,
        out_len: *mut usize,
    ) -> TeptrisStatus;
    pub fn teptris_schema_free(sch: *mut teptris_schema);
}

/* --- source map spans (teptris/teptris.h, engine 0.3.40+, #250) --- */

pub type TeptrisSpanKind = c_int;
pub const TEPTRIS_SPAN_KEYVALUE: c_int = 1;
pub const TEPTRIS_SPAN_TABLE: c_int = 2;
pub const TEPTRIS_SPAN_TABLE_ARRAY: c_int = 3;
pub const TEPTRIS_SPAN_COMMENT: c_int = 4;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct teptris_span_entry {
    pub kind: TeptrisSpanKind,
    pub start_offset: usize,
    pub end_offset: usize,
    pub line: usize,
    pub column: usize,
    pub key: *const c_char,
    pub key_len: usize,
    pub key_start: usize,
    pub key_end: usize,
    pub value_start: usize,
    pub value_end: usize,
}

extern "C" {
    pub fn teptris_document_sourcemap(doc: *const teptris_document) -> *mut teptris_sourcemap;
    pub fn teptris_sourcemap_free(m: *mut teptris_sourcemap);
    pub fn teptris_sourcemap_count(m: *const teptris_sourcemap) -> usize;
    pub fn teptris_sourcemap_get(
        m: *const teptris_sourcemap,
        i: usize,
        out: *mut teptris_span_entry,
    ) -> TeptrisStatus;
    pub fn teptris_sourcemap_find(
        m: *const teptris_sourcemap,
        path: *const c_char,
        path_len: usize,
        out: *mut teptris_span_entry,
    ) -> TeptrisStatus;

    /* --- multi-error diagnostics (teptris#249) --- */
    pub fn teptris_parse_diagnostics(
        data: *const c_char,
        len: usize,
        opts: *const teptris_options,
        out: *mut *mut teptris_diagnostics,
    ) -> TeptrisStatus;
    pub fn teptris_diagnostics_count(d: *const teptris_diagnostics) -> usize;
    pub fn teptris_diagnostics_at(d: *const teptris_diagnostics, i: usize) -> *const teptris_error;
    pub fn teptris_diagnostics_free(d: *mut teptris_diagnostics);

    /* --- format-preserving CST mutation (teptris#252, engine 0.3.41) --- */
    pub fn teptris_node_set_value(
        doc: *mut teptris_document,
        node: *const teptris_node,
        text: *const c_char,
        len: usize,
    ) -> TeptrisStatus;
    pub fn teptris_node_table_set_value(
        doc: *mut teptris_document,
        table: *const teptris_node,
        key: *const c_char,
        key_len: usize,
        text: *const c_char,
        len: usize,
    ) -> TeptrisStatus;
    pub fn teptris_node_table_remove(
        doc: *mut teptris_document,
        table: *const teptris_node,
        key: *const c_char,
        key_len: usize,
    ) -> TeptrisStatus;
    pub fn teptris_node_array_append(
        doc: *mut teptris_document,
        array: *const teptris_node,
        text: *const c_char,
        len: usize,
    ) -> TeptrisStatus;
    pub fn teptris_node_table_rename_key(
        doc: *mut teptris_document,
        table: *const teptris_node,
        key: *const c_char,
        key_len: usize,
        new_key: *const c_char,
        new_key_len: usize,
    ) -> TeptrisStatus;
    pub fn teptris_document_table_remove(
        doc: *mut teptris_document,
        table: *const teptris_node,
    ) -> TeptrisStatus;
    pub fn teptris_document_emit_preserving(
        doc: *const teptris_document,
        buf: *mut *mut c_char,
        len: *mut usize,
    ) -> TeptrisStatus;

    /* --- engine path lookup + node spans (teptris#259, engine 0.3.42) --- */
    pub fn teptris_document_lookup(
        doc: *const teptris_document,
        path: *const c_char,
        path_len: usize,
        out: *mut *const teptris_node,
    ) -> TeptrisStatus;
    pub fn teptris_node_lookup(
        node: *const teptris_node,
        path: *const c_char,
        path_len: usize,
        out: *mut *const teptris_node,
    ) -> TeptrisStatus;
    pub fn teptris_document_node_span(
        doc: *const teptris_document,
        node: *const teptris_node,
        start: *mut usize,
        end: *mut usize,
    ) -> TeptrisStatus;
}
