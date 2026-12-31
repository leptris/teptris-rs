#!/usr/bin/env bash
# build_engine.sh — build the engine shared library from the checked-out
# engine source and print the library path on the LAST stdout line.
#
# Contract (docs/runtime-native-release.md §3.2): rust-crate-ci.yml
# checks out the engine at the SSOT engine tag (v<engine_version> from
# leptris-runtime.toml) into ENGINE_SRC, runs this script, and exports
# TEPTRIS_LIB_PATH=<last stdout line> for cargo build/test/clippy.
#
# Build progress goes to stderr: the caller reads stdout through
# `tail -n 1`, so anything else printed to stdout would be dropped
# from the run log.
set -euo pipefail

: "${ENGINE_SRC:?ENGINE_SRC must point at the teptris engine checkout}"
[ -d "$ENGINE_SRC" ] || {
  echo "::error::ENGINE_SRC is not a directory: $ENGINE_SRC" >&2
  exit 1
}

src="$(cd "$ENGINE_SRC" && pwd)"
build="$src/build-shared"

cmake -B "$build" -S "$src" \
  -DCMAKE_BUILD_TYPE=Release \
  -DTEPTRIS_BUILD_SHARED=ON -DTEPTRIS_BUILD_STATIC=OFF \
  -DBUILD_TESTING=OFF -DTEPTRIS_BUILD_CLI=OFF >&2
cmake --build "$build" --config Release >&2

# The shared library (dylib on macOS, .so on Linux; the exact file, not
# a directory — build.rs accepts either but prints it in CI logs).
candidates="$(find "$build" \( -type f -o -type l \) -print 2>/dev/null \
  | grep -iE '(^|/)(lib)?teptris\.(dylib|so|dll)$' || true)"
lib="$(printf '%s\n' "$candidates" | sed -n '1p')"
[ -n "$lib" ] || {
  echo "::error::libteptris shared library not found under $build" >&2
  exit 1
}

printf '%s\n' "$lib"
