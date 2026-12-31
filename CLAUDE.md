# CLAUDE.md — teptris-rs

## Mission

Be the best TOML parser and builder ever made — in C, Ruby, Rust, and
JS — measured, not claimed. This binding's bar, and the family
ledger/plan, live in the engine's
[BEST-EVER.md](https://github.com/leptris/teptris/blob/main/BEST-EVER.md).
"At parity" or "unmeasured" is an open gap.

## Operating laws (this binding)

- Version is 3-part semver (current: 0.4.9); releases are
  release-plz-driven — a `fix:`/`feat:` commit seeds the proposal, the
  proposal PR's changelog is deduped ON the proposal branch (cliff
  regenerates from commits and duplicates hand-written Unreleased
  content), then merged; the release workflow (`leptris/.github`
  rust-crate-release.yml via .github/workflows/release.yml) publishes
  to crates.io via Trusted Publishing (release-plz has `publish = false`
  and creates the tag + GitHub release).
- The runtime SSOT is `leptris-runtime.toml` (engine_version,
  package_version, [rust] toolchain/msrv) — **a version-moving commit
  moves engine_version, package_version and vendor/teptris/ENGINE_REF
  together**; the shared CI's plan job fails on drift. The published
  crate links the consumer's libteptris (TEPTRIS_LIB_PATH / `-lteptris`);
  CI builds the pinned engine source via `scripts/build_engine.sh`
  (ENGINE_SRC) and the shared CI lanes come from
  `.github/workflows/ci.yml` (rust-crate-ci.yml caller).
- Token identity for the release train: `github.token` (no
  RELEASE_TOKEN secret is configured here); release PRs made with it do
  not re-trigger pull_request workflows.
- Every release is gated by a published-crate smoke: `cargo add` from
  crates.io in a throwaway project, build against the current engine
  shared lib (TEPTRIS_LIB_PATH + DYLD_LIBRARY_PATH on macOS), parse.
- serde: DECLINED by the owner (2026-12-06) - this crate is
  dependency-free by contract; users who need serde use yeptris (the YAML
  sibling). The 0.3.35 line briefly carried a default serde feature; it is
  removed, do not reintroduce it.
- All changes through PRs (rebase-merge); cargo test gates the merge.
