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
    #[cfg(not(feature = "vendored"))]
    assert!(
        teptris::ENGINE_REV.is_none(),
        "the dynamic build cannot know the engine revision"
    );
}

#[test]
fn engine_version_is_the_pinned_release() {
    assert_eq!(teptris::engine_version(), "0.3.44");
    #[cfg(feature = "vendored")]
    assert!(
        teptris::ENGINE_REV
            .expect("vendored builds report ENGINE_REV")
            .starts_with("refs/tags/v0.3.44 "),
        "the vendored snapshot is the v0.3.44 release"
    );
}
