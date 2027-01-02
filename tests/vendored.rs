//! Vendored engine snapshot contract (teptris-rs#99): under the
//! `vendored` feature the crate compiles the checked-in snapshot
//! (`vendor/teptris`) and reports its ENGINE_REF; the default build
//! links the installed engine dynamically and reports no revision.

#[test]
fn engine_rev_agrees_with_the_linked_engine_version() {
    let linked = teptris::engine_version();
    match teptris::ENGINE_REV {
        Some(rev) => {
            assert!(rev.ends_with(')'), "ENGINE_REV carries the commit: {rev}");
            let tag = rev.split_whitespace().next().expect("ENGINE_REF ref token");
            assert_eq!(tag, format!("refs/tags/v{linked}"));
        }
        None => assert!(!linked.is_empty()),
    }
    #[cfg(feature = "vendored")]
    assert!(
        teptris::ENGINE_REV.is_some(),
        "vendored builds report their snapshot revision"
    );
    #[cfg(all(feature = "wasm", target_arch = "wasm32"))]
    assert!(
        teptris::ENGINE_REV.is_some(),
        "wasm builds compile the snapshot and report its revision"
    );
    #[cfg(not(any(feature = "vendored", all(feature = "wasm", target_arch = "wasm32"))))]
    assert!(
        teptris::ENGINE_REV.is_none(),
        "the dynamic build cannot know the engine revision"
    );
}

#[test]
fn engine_version_is_the_pinned_release() {
    assert_eq!(teptris::engine_version(), "0.3.46");
    #[cfg(feature = "vendored")]
    assert!(
        teptris::ENGINE_REV
            .expect("vendored builds report ENGINE_REV")
            .starts_with("refs/tags/v0.3.46 "),
        "the vendored snapshot is the v0.3.46 release"
    );
}

/// teptris#288: the freestanding wasm feature compiles
/// `vendor/teptris/wasm/shim/` — the snapshot must carry it (engine
/// v0.3.46+), so a snapshot refresh can never drop the shim silently.
#[test]
fn vendored_snapshot_carries_the_wasm_shim() {
    let shim =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("vendor/teptris/wasm/shim/shim.c");
    assert!(
        shim.is_file(),
        "the vendored engine snapshot must carry wasm/shim (engine v0.3.46+): {}",
        shim.display()
    );
}
