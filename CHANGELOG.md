# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Freestanding wasm32 feature + engine 0.3.46 rides (crate 0.4.14)


### Fixed

- Engine_repo is leptris/teptris, not teptris/teptris


### Other

- Reuse thread-local parse and op-stream buffers

- Clear clippy -D warnings for the shared CI lint lane

- Move onto the org-shared runtime release and CI callers (leptris/.github#2)

- Add report-only binding-surface-parity caller (leptris/.github#10)


### Added

- Engine 0.3.46 rides (crate 0.4.14; the pin and the vendored snapshot move together) - the freestanding wasm wave (teptris#288)
- Freestanding `wasm32-unknown-unknown` build (teptris#288): the opt-in `wasm` feature compiles the vendored engine snapshot + its self-contained libc shim (`wasm/shim/` in the snapshot) into the crate - no OS libc, no libteptris. Every shim symbol is weak so the crate links next to leptris's wasm shim in one module (canon-rs bundle) without duplicate symbols; `malloc`/`free`/`realloc` route through `teptris_rust_alloc`/`dealloc`/`realloc` wrappers over `std::alloc`; `ENGINE_REV` is reported. Inert on native targets; macOS wasm builds need `AR_wasm32_unknown_unknown=llvm-ar`
- Engine 0.3.45 rides (crate 0.4.13; the pin and the vendored snapshot move together) - the streaming-writer / emit wave (teptris#289, teptris-rs#127): RAW-NUMBER writer op, writer output drain and Ruby Float#inspect float style
- Streaming TOML writer, exact numeric passthrough and Ruby float spelling (#127, engine teptris#289): `Value::RawNumber(String)` emits a validated TOML number lexeme verbatim (big integers, `BigDecimal` lexemes); `FloatStyle::Ruby` spells floats as Ruby `Float#inspect`; `EmitOptions { string_style, float_style }` with the `EmitOptions::toml_rb()` preset; `Writer<W: io::Write>` streams TOML to any sink with a granular op-grammar API (key/scalar/table/AoT/inline) and `write_table`/`write_value` Value streaming, byte-identical to `dump_with`; `WriterError`; `benches/writer_tier.rs`
- Engine 0.3.44 rides (crate 0.4.12; the pin and the vendored snapshot move together) - the small-document wave (teptris#284): arena first-block sizing for small documents and inline writer frames
- Engine 0.3.43 rides (crate 0.4.11; the pin and the vendored snapshot move together) - the fuzz-lane fixes (teptris#271 diagnostics error-position cursor, teptris#274 CST emit entry index) are in this tag
- Engine 0.3.41 rides (crate 0.4.8; the pin and the vendored snapshot move together) - the engine's CST path (teptris#252) is in this tag
- Source-map spans: `Document::sourcemap() -> Option<Vec<Span>>` with `SpanKind`/`Span`, and `Document::span(path) -> Option<(usize, usize)>` for dotted-path value lookup (#108, teptris#250)
- Multi-error diagnostics: `diagnostics(&[u8]) -> Vec<Diagnostic>` and `diagnostics_with(&[u8], &LoadOptions)` - every confirmed error in source order; the first equals the default parse error (#109, teptris#249)
- CST format-preserving edits on `Document`: `set_value`, `table_set`, `table_remove`, `array_append`, `emit_preserving` - parse, mutate, emit with every untouched byte kept (#110, teptris#252)
- `ParseError` carries the engine E5 byte span: `start_offset` / `end_offset` (#111)
- Engine 0.3.42 rides (crate 0.4.9; the pin and the vendored snapshot move together) - engine path lookup (teptris#259) and the CST rename/remove-table mutators (teptris#260) are in this tag
- `Document::get(path) -> Result<Option<Value>, Error>`: the value at a TOML path through the engine path grammar (bare, basic-quoted with escapes decoded, literal-quoted keys, 0-based array and array-of-tables indices); `Ok(None)` for an unresolved path, `Err(ERR_ARG)` for a malformed one (#114, teptris#259)
- Engine path lookup adoption: `Document::set_value` / `table_set` / `table_remove` / `array_append` resolve paths via `teptris_document_lookup`, and `Document::span(path)` resolves via lookup + `teptris_document_node_span` (array-indexed paths get their value span; section paths get their header span) (#114, teptris#259)
- CST mutators on `Document`: `rename_key(table_path, key, new_key)` and `remove_table(path)` - format-preserving key rename and section removal (#114, teptris#260)

### Added

- Vendored engine snapshot build — no system libteptris needed ([#99](https://github.com/leptris/teptris-rs/pull/99))


### Other

- Rustfmt import order in build.rs


### Added

- Remove serde - the crate is dependency-free by owner ruling; serde users use yeptris (BREAKING)


### Fixed

- The report-only bench runs plan_tier - serde_tier is gone with the serde removal

- Workflow_dispatch rides - a dropped push webhook must not strand a landed version


### Other

- Cargo fmt after the serde removal; drop the cfg-gated mod declaration rustfmt resolved

- Release v0.3.35


### Fixed

- The lib dir is a native path on windows - git-bash pwd emits MSYS paths the build script cannot resolve


### Other

- Engine 0.3.34 rides - crate 0.3.35, the pin moves, and the CI gains its windows leg (msvc)


### Fixed

- Guard the rpath link-arg off msvc - link.exe takes -Wl verbatim ([#82](https://github.com/leptris/teptris-rs/pull/82))


### Added

- Engine 0.3.27 rides - the crate matches the engine version

## [0.3.26] - 2026-11-07

### Added

- The long-tail escape fix rides engine v0.3.26


## [0.3.22] - 2026-11-03

### Added
- the 2026 schema surface rides engine v0.3.22:
  unevaluatedProperties/unevaluatedItems with full annotation
  semantics, \$dynamicRef/\$recursiveRef, contentSchema, and the
  date-time-local/time-local formats
- a regression test asserting the new surface through the binding

## [0.3.21] - 2026-11-03

### Added
- the taplo parity surface rides engine v0.3.21: draft-07
  `dependencies` (both forms), `additionalItems`, tuple `items`,
  `contentEncoding`/`contentMediaType`, the 21-name enforced format
  set (including taplo's `semver`/`semver-requirement`), exact-decimal
  `multipleOf`, and `Z`/`+00:00` datetime const spellings
- a regression test asserting the new surface through the binding

## [0.3.20] - 2026-11-02

### Added

- `schema::Schema` — JSON Schema 2020-12 practical subset validation
  (compile-once/validate-many), typed `Violation`s
  (`path`/`schema_path`/`message`), `validate_doc` reuse of a parsed
  `Document`, and compile-time rejection of unsupported constructs
  (`SchemaCompileError::diag`). The engine pin rides v0.3.20
  ([SCHEMAS.md](https://github.com/leptris/teptris/blob/main/SCHEMAS.md)).

## [0.3.19] - 2026-11-02

### Changed

- The engine pin rides v0.3.19 (audit 14: the contracts documented - the edit error contract, the borrowed-read contract, the truthfulness row at reality).

## [0.3.18] - 2026-11-01

### Changed

- The engine pin rides v0.3.18 (the ledger meets the shipped surface; the CLI error text meets v3). README documents edit_scalar + walk_borrowed.

## [0.3.17] - 2026-11-01

### Added

- borrowed AoT entry accessors - aot_table + nested table/aot reads reach full-schema parity with owned (the bench cell reads every element name zero-copy: 1.76 ms vs 2.17 ms serde derive on the shared corpus, host-local)

### Fixed

- the engine pin rides v0.3.17 (edit v3: dotted key lines continuing the open section)

## [0.3.16] - 2026-10-31

### Added

- edit_scalar - the format-preserving editor surfaces in Rust (multiline + inline targets splice; CRLF kept; rides engine v0.3.16)

## [0.3.15] - 2026-10-31

### Fixed

- The engine pin rides v0.3.15 (HH:MM at true EOF overread one byte - the nightly fuzz find)

## [0.3.14] - 2026-10-31

### Changed

- The engine pin rides v0.3.14 (the format-preserving edit + the edit fuzz lane)

### Added

- The borrowed walk - PlanResult typed getters over the engine result view


## [0.3.12] - 2026-10-31

### Changed

- This wave release rides engine v0.3.12 per the all-runtimes law
  (CRLF multi-line normalization + the dotted-key depth ceiling - the
  rust surface's own code is unchanged; the crate links the engine
  from source, so consumers pick the fixes up when they rebuild)

## [0.3.11] - 2026-10-30

### Fixed

- The rust toolchain is pinned (the fmt gate passed PR #41 and failed
  main when stable floated between runs)
- The empty-key writer contract is pinned at the rust surface (engine
  v0.3.10 emits quoted empty keys; the rust builder path was never
  broken)
- This wave release rides engine v0.3.11 per the all-runtimes law
  (v0.3.11 repairs the v0.3.10 array-marker regression in the op-stream
  writer; the rust builder path was unaffected)


## [0.3.9] - 2026-10-30

### Changed

- The crate version now matches the engine version it is validated
  against (owner ruling, 2026-10-30): teptris-rs 0.3.9 rides engine
  v0.3.9. The old 0.1.x line is retired; every future crate release
  carries the engine's number per the family all-runtimes law.

## [0.1.7] - 2026-10-29

### Added

- The plan tier - plan-direct extraction vs the derive path: the
  descriptor's crossover measured (1.52x over serde derive at 2/8
  planned fields, parity at 4/8, 0.69x at full breadth - the
  owned-Value walk is a selective-extraction tool; the parse floor
  sits 2.59x under derive), plus the multi-pair inline-table
  roundtrip test pinning the engine-writer contract (teptris#150) at
  the rust surface
- The all-runtimes release law: this wave release rides engine
  v0.3.9 (CI builds against its tag; the crate links the engine from
  source, so consumers pick the fix up when they rebuild)

## [0.1.6] - 2026-10-22

### Added

- Serde support - from_str/to_string into your structs, Value/Table/Datetime derive-compatible (B2)

### Other

- The plan-fusion ceiling - derive minus Value is 11.6% (0.26 ms of 2.29)

- The serde tier - derive-vs-derive vs the toml crate (B2's cell)

- Ci badge (X4)

- Cargo fmt on the extended tier

- The roundtrip cell vs the toml crate + toml_edit

- Checked-in TOML corpus stays LF (windows autocrlf would shift multiline strings in the differential)

- Cargo fmt

- Binding-level differential vs the toml crate (B5)

- The mission - CLAUDE.md + README banner (BEST-EVER bar)

## [0.1.5] - 2026-10-18

### Fixed

- CI builds against engine tag v0.3.4 — `teptris_plan_build` no longer
  writes debug output to stderr (a DBG fprintf shipped in the v0.3.2
  depth gate spammed one line per plan row in every host).

## [0.1.4] - 2026-10-18

### Fixed

- CI builds against engine tag v0.3.3 (was: engine `main`) — brings the
  plan depth cap (engine v0.3.2) and the dom clone NULL-memcpy UB guards
  (engine v0.3.3) into every CI build; the pin moves with the release
  per the family versioning law.

## [0.1.3] - 2026-10-17

### Added

- Dump_json_natural — the natural-JSON emit for hosts
- Descriptor — planned-key materialization; sibling nested rows no
  longer share a sub-plan
- The descriptor-plan API and the JSON emit surface in the readme

### Fixed

- Drop the author byline — commit.author is an object
- Engine version assert must not hard-code the minor — CI builds
  against the engine main line
- Only feat/fix commits trigger release PRs
- actions/checkout v7 — clears the Node.js 20 deprecation annotation

### Other

- The rust tier — teptris-rs vs the toml crate
- Run on github.token — the org PAT 404s in this repo
- The action's command is release-pr, not update
- Decouple release-PR opening from registry auth
