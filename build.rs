//! Link against libteptris — or compile the bundled engine sources.
//!
//! Resolution order (the leptris bindings/rust model):
//!   1. `vendored` feature — compile the checked-in engine snapshot
//!      (`vendor/teptris/`, pinned by `vendor/teptris/ENGINE_REF`)
//!      with the cc crate and link it statically. Explicit opt-in
//!      (teptris-rs#99): it wins over everything below, so
//!      `cargo add teptris --features vendored` works with no engine
//!      installed. Never fetches — crates.io builds have no network.
//!   2. TEPTRIS_LIB_PATH — full path to the shared library file, or a
//!      directory containing it. CI sets this after building the C
//!      library from source.
//!   3. Fallback: system linker search (`-lteptris`).
//!
//! wasm32-unknown-unknown with the `wasm` feature (teptris#288)
//! compiles the engine snapshot + its freestanding libc shim into the
//! crate from `vendor/teptris/` (engine v0.3.46+ carries `wasm/shim/`).

use std::env;
#[cfg(any(feature = "vendored", feature = "wasm"))]
use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    // The wasm feature is target-gated: only a wasm32 target compiles
    // the snapshot's freestanding build; on native targets it is inert
    // and the normal resolution below applies.
    #[cfg(feature = "wasm")]
    {
        if env::var_os("CARGO_FEATURE_WASM").is_some()
            && env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32")
        {
            build_wasm();
            return;
        }
    }
    // cfg(feature) works in build scripts: cargo passes the feature
    // cfgs to build.rs compilation, so the cc machinery (and the
    // optional cc build-dependency) exists only under vendored.
    #[cfg(feature = "vendored")]
    {
        if env::var_os("CARGO_FEATURE_VENDORED").is_some() {
            build_vendored();
            return;
        }
    }
    // The lib path changes the emitted link directives; without this
    // the build script output is cached across TEPTRIS_LIB_PATH
    // changes and tests link a stale library.
    println!("cargo:rerun-if-env-changed=TEPTRIS_LIB_PATH");
    let name = "teptris";
    if let Ok(path) = env::var("TEPTRIS_LIB_PATH") {
        let mut p = PathBuf::from(&path);
        if !p.exists() {
            // this crate sits at bindings/rust: a repo-relative path
            // resolves against EVERY ancestor of the crate, not just
            // the parent (the one-level-up probe misses the root)
            if let Ok(manifest) = env::var("CARGO_MANIFEST_DIR") {
                for anc in Path::new(&manifest).ancestors().skip(1) {
                    let cand = anc.join(&p);
                    if cand.exists() {
                        p = cand;
                        break;
                    }
                }
            }
        }
        let dir: PathBuf = if p.is_file() {
            p.parent().unwrap().to_path_buf()
        } else {
            p.clone()
        };
        let dir = dir.canonicalize().unwrap_or(dir);
        let found = if p.is_file() { Some(p) } else { find_lib(&p) };
        assert!(
            found.is_some(),
            "TEPTRIS_LIB_PATH set but no libteptris shared library found under {path}"
        );
        println!("cargo:rustc-link-search=native={}", dir.display());
        println!("cargo:rustc-link-lib=dylib={name}");
        // Let test binaries find the dylib at run time without
        // requiring DYLD_LIBRARY_PATH. MSVC's link.exe takes -Wl,...
        // verbatim and fails the link (#82), and PE has no rpath — the
        // loader searches the exe directory and PATH, which the
        // link-search emit above already serves.
        if env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
            println!("cargo:rustc-link-arg=-Wl,-rpath,{}", dir.display());
        }
        return;
    }
    println!("cargo:rustc-link-lib=dylib={name}");
}

fn find_lib(dir: &Path) -> Option<PathBuf> {
    let prefixes = ["lib", ""];
    let exts = ["dylib", "so", "dll"];
    for ext in exts {
        for prefix in prefixes {
            let cand = dir.join(format!("{prefix}teptris.{ext}"));
            if cand.exists() {
                return Some(cand);
            }
        }
    }
    None
}

/// Issue #99: compile the checked-in engine snapshot into the crate.
///
/// The snapshot under `vendor/teptris/` is the engine repository's own
/// tree (`src/`, `CMakeLists.txt`, `LICENSE.md`), exported with
/// `git archive` at the release recorded in `ENGINE_REF` — never
/// hand-edited. The engine's own files stay the single source of
/// truth: the TU list is PARSED out of the snapshot's
/// `src/CMakeLists.txt` (`set(TEPTRIS_SOURCES …)`), so a snapshot
/// refresh is a pure file replacement with zero build.rs edits
/// (README.adoc, "Vendored engine snapshot").
#[cfg(feature = "vendored")]
fn build_vendored() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let snap = manifest.join("vendor").join("teptris");
    assert!(
        snap.join("src").is_dir() && snap.join("ENGINE_REF").is_file(),
        "vendored engine snapshot missing under {} — the vendored feature compiles the checked-in snapshot; it never fetches",
        snap.display()
    );

    // Every snapshot file is a build input: any change (a refresh)
    // reruns this script. Per-file, not per-directory, so stale cargo
    // versions that scan directories shallowly still rerun.
    let mut inputs = Vec::new();
    collect_files(&snap, &mut inputs);
    for f in &inputs {
        println!("cargo:rerun-if-changed={}", f.display());
    }

    let (tag, commit) = engine_ref(&snap);
    println!("cargo:rustc-env=TEPTRIS_ENGINE_REV={tag} ({commit})");

    let version = project_version(&snap.join("CMakeLists.txt"));
    let expected_tag = format!("refs/tags/v{}.{}.{}", version.0, version.1, version.2);
    assert!(
        tag == expected_tag,
        "ENGINE_REF ({tag}) and the snapshot's CMakeLists project(VERSION) ({expected_tag}) \
         disagree — refresh the snapshot as ONE unit (README.adoc, Vendored engine snapshot)"
    );

    let sources = cmake_sources(&snap.join("src/CMakeLists.txt"));
    // Parser regression gates: losing one of these must fail loudly
    // here, not as a confusing link error (or worse, a stub build).
    for anchor in [
        "teptris/api.c",
        "teptris/parse/parser.c",
        "teptris/emit/emitter.c",
    ] {
        assert!(
            sources.iter().any(|s| s == Path::new(anchor)),
            "parsed source list lost the anchor {anchor} — the CMake parser regressed"
        );
    }

    let msvc = env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    let mut build = cc::Build::new();
    // The engine's own compile shape: C99 with extensions off
    // (CMakeLists.txt CMAKE_C_STANDARD 99 / C_EXTENSIONS OFF). MSVC
    // has no C99 flag — the engine's CMake build passes none there
    // either.
    if !msvc {
        build.std("c99");
    }
    build.include(snap.join("src/include"));
    build.include(snap.join("src"));
    for f in &sources {
        build.file(snap.join("src").join(f));
    }
    build.compile("teptris_vendored");

    // libm is separate from libc on Linux/BSD/Android (the schema
    // layer uses C99 math); folded on macOS/iOS/Windows.
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" && target_os != "macos" && target_os != "ios" {
        println!("cargo:rustc-link-lib=m");
    }
}

/// Per-file `rerun-if-changed` over the snapshot — the whole tree is
/// build input; a refresh (any file) reruns this script.
#[cfg(any(feature = "vendored", feature = "wasm"))]
fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir)
        .expect("vendored snapshot readable")
        .flatten()
    {
        let p = entry.path();
        if p.is_dir() {
            collect_files(&p, out);
        } else {
            out.push(p);
        }
    }
}

/// The `(ref, commit)` pair from ENGINE_REF — comment lines skipped;
/// the file is two tagged lines (`ref …` / `commit …`).
#[cfg(any(feature = "vendored", feature = "wasm"))]
fn engine_ref(snap: &Path) -> (String, String) {
    let text = fs::read_to_string(snap.join("ENGINE_REF")).expect("vendor/teptris/ENGINE_REF");
    let mut tag = None;
    let mut commit = None;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(v) = line.strip_prefix("ref ") {
            tag = Some(v.trim().to_string());
        }
        if let Some(v) = line.strip_prefix("commit ") {
            commit = Some(v.trim().to_string());
        }
    }
    (
        tag.expect("ENGINE_REF: no `ref` line"),
        commit.expect("ENGINE_REF: no `commit` line"),
    )
}

/// The `project(teptris VERSION X.Y.Z)` line — the engine's versioning
/// single source of truth (the build.rs tag cross-check pins the
/// snapshot to it).
#[cfg(any(feature = "vendored", feature = "wasm"))]
fn project_version(cmake: &Path) -> (u32, u32, u32) {
    let text = fs::read_to_string(cmake).expect("snapshot CMakeLists.txt");
    let mut ver = None;
    for line in text
        .lines()
        .skip_while(|l| !l.trim_start().starts_with("project(teptris"))
        .take(8)
    {
        let mut tok = line.split_whitespace();
        if tok.next() == Some("VERSION") {
            ver = tok.next().map(str::to_string);
            break;
        }
        if line.trim_start().starts_with(')') {
            break;
        }
    }
    let ver = ver.expect("project(teptris …) has no VERSION line");
    let parts: Vec<u32> = ver
        .split('.')
        .map(|p| p.parse().expect("numeric project VERSION part"))
        .collect();
    assert_eq!(
        parts.len(),
        3,
        "project VERSION not major.minor.patch: {ver}"
    );
    (parts[0], parts[1], parts[2])
}

/// Every TU the snapshot's `src/CMakeLists.txt` puts on TEPTRIS_SOURCES
/// (`set(TEPTRIS_SOURCES …)` plus any `list(APPEND TEPTRIS_SOURCES …)`
/// addition).
#[cfg(any(feature = "vendored", feature = "wasm"))]
fn cmake_sources(cmake: &Path) -> Vec<PathBuf> {
    let text = fs::read_to_string(cmake).expect("snapshot src/CMakeLists.txt");
    // Comment-stripped token stream over the whole file; the calls are
    // few and short, so "ends-with-paren closes the call" is enough.
    let mut toks: Vec<&str> = Vec::new();
    for line in text.lines() {
        let line = match line.find('#') {
            Some(i) => &line[..i],
            None => line,
        };
        toks.extend(line.split_whitespace());
    }
    let mut srcs: Vec<PathBuf> = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        let is_list_call = toks[i] == "set(TEPTRIS_SOURCES"
            || (toks[i] == "list(APPEND" && toks.get(i + 1).copied() == Some("TEPTRIS_SOURCES"));
        if is_list_call {
            let mut j = if toks[i] == "set(TEPTRIS_SOURCES" {
                i + 1
            } else {
                i + 2
            };
            while j < toks.len() && !toks[j].ends_with(')') {
                add_source(&mut srcs, toks[j]);
                j += 1;
            }
            assert!(
                j < toks.len(),
                "TEPTRIS_SOURCES call not closed in src/CMakeLists.txt"
            );
            add_source(&mut srcs, toks[j].strip_suffix(')').expect("closing paren"));
            i = j + 1;
        } else {
            i += 1;
        }
    }
    assert!(
        srcs.len() >= 20,
        "parsed an implausible TU count ({}) from the snapshot — the CMake parser regressed",
        srcs.len()
    );
    srcs
}

#[cfg(any(feature = "vendored", feature = "wasm"))]
fn add_source(srcs: &mut Vec<PathBuf>, tok: &str) {
    assert!(
        !tok.contains('$'),
        "generator expression in TEPTRIS_SOURCES: {tok} — build.rs cannot resolve it"
    );
    if tok.ends_with(".c") && !srcs.contains(&PathBuf::from(tok)) {
        srcs.push(PathBuf::from(tok));
    }
}

/// teptris#288: compile the engine snapshot + its freestanding libc
/// shim INTO the crate for wasm32-unknown-unknown (no OS libc, no
/// libteptris). The shim routes malloc/free/realloc through the
/// teptris_rust_alloc/dealloc/realloc wrappers in src/lib.rs
/// (std::alloc) so one allocator serves the whole module; every shim
/// symbol is weak, so linking next to leptris's wasm shim in one
/// module resolves to the strong leptris definitions.
#[cfg(feature = "wasm")]
fn build_wasm() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let snap = manifest.join("vendor").join("teptris");
    let shim = snap.join("wasm").join("shim");
    assert!(
        snap.join("src").is_dir()
            && snap.join("ENGINE_REF").is_file()
            && shim.join("shim.c").is_file(),
        "vendored engine snapshot missing under {} — the wasm feature compiles the checked-in snapshot (engine v0.3.46+ carries wasm/shim); it never fetches",
        snap.display()
    );
    let mut inputs = Vec::new();
    collect_files(&snap, &mut inputs);
    for f in &inputs {
        println!("cargo:rerun-if-changed={}", f.display());
    }
    let (tag, commit) = engine_ref(&snap);
    println!("cargo:rustc-env=TEPTRIS_ENGINE_REV={tag} ({commit})");
    let version = project_version(&snap.join("CMakeLists.txt"));
    let expected_tag = format!("refs/tags/v{}.{}.{}", version.0, version.1, version.2);
    assert!(
        tag == expected_tag,
        "ENGINE_REF ({tag}) and the snapshot's CMakeLists project(VERSION) ({expected_tag}) disagree — refresh the snapshot as ONE unit"
    );

    let sources = cmake_sources(&snap.join("src/CMakeLists.txt"));
    for anchor in [
        "teptris/api.c",
        "teptris/parse/parser.c",
        "teptris/emit/emitter.c",
    ] {
        assert!(
            sources.iter().any(|s| s == Path::new(anchor)),
            "parsed source list lost the anchor {anchor} — the CMake parser regressed"
        );
    }

    // Host gcc cannot emit wasm; rustc's sysroot ships a clang that can.
    let clang_default = env::var_os("CC_wasm32_unknown_unknown").is_none();

    let mut engine = cc::Build::new();
    engine.target("wasm32-unknown-unknown");
    if clang_default {
        engine.compiler("clang");
    }
    engine.opt_level(2);
    engine.std("c99");
    // wasm32 has no 128-bit multiply and a freestanding link carries no
    // compiler-rt (__multi3/__lshrti3): ryu's portable 64-bit path is
    // the same correctly-rounded algorithm without uint128_t.
    engine.define("RYU_ONLY_64_BIT_OPS", None);
    // The shim's headers first: on this target the engine's
    // <string.h>/<stdio.h>/<stdlib.h>/... are the freestanding ones.
    engine.include(&shim);
    engine.include(snap.join("src/include"));
    engine.include(snap.join("src"));
    for f in &sources {
        engine.file(snap.join("src").join(f));
    }
    // Engine archive first, then the libc archive: the engine's
    // undefined libc symbols pull the shim object in.
    engine.compile("teptris_wasm");

    let mut libc = cc::Build::new();
    libc.target("wasm32-unknown-unknown");
    if clang_default {
        libc.compiler("clang");
    }
    libc.opt_level(2);
    // Keep clang from folding the shim's own memcpy/memset loops into
    // calls to themselves.
    libc.flag("-fno-builtin");
    // malloc/free/realloc route through teptris_rust_alloc/dealloc/
    // realloc in src/lib.rs (over std::alloc): one allocator for the
    // whole module.
    libc.define("TEPTRIS_SHIM_RUST_ALLOC", None);
    libc.include(&shim);
    libc.file(shim.join("shim.c"));
    libc.compile("teptris_wasm_shim");
}
