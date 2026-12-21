#!/usr/bin/env bash
#
# The verification gates of this repository, in four tiers. Every gate of the original full
# verification exists in exactly one working tier, and the `full` tier reproduces that original
# gate list exactly (the one change: its conversion-matrix gate runs the matrix in full mode,
# which no other tier does). Each gate prints its own elapsed time.
#
#     scripts/verify.sh            # the fast tier (the default)
#     scripts/verify.sh verify     # the fast tier
#     scripts/verify.sh corpus     # the corpus tier
#     scripts/verify.sh matrix     # the conversion matrix (default mode)
#     scripts/verify.sh full       # every gate, the matrix in full mode (~3 h with the corpus)
#     make verify / verify-corpus / verify-matrix / verify-full   # the same four
#
# The tiers and when to run them:
#
#   verify (fast, under ten minutes warm)
#       What every change runs: formatting, Clippy with warnings denied over the whole feature
#       matrix, the test suites (debug for the default features, release for the default-off
#       feature combinations, whose debug fixtures are measured slow; the corpus suites
#       self-skip — the tier unsets BIODIVINE_CORPUS and the REQUIRE flags, so the run is the
#       same with or without the corpus), the minimum-supported-Rust-version builds, and rustdoc
#       with warnings denied.
#   verify-corpus (about an hour and a half with the corpus)
#       What a goal completion runs: every corpus-gated suite with its REQUIRE flag set (a
#       self-skipped acceptance test is not a passed test), the release-mode converter and
#       corpus suites, and the conversion matrix in its default mode. Needs BIODIVINE_CORPUS.
#   verify-matrix
#       The conversion matrix alone, in its default mode: what a change to the matrix (or to a
#       converter, when the matrix behaviour is what changed) runs.
#   verify-full (about three hours with the corpus)
#       The original gate list, with the matrix in full mode (every one of the 56 pairs of
#       every model, both rounds). Only at the completion of a major goal and in the final
#       check; never as part of everyday work.
#
# Hygiene: the gates run sequentially under an exclusive lock (a second run fails fast instead
# of racing the first), and this repository's verification and the BMA library's verification
# must never run in parallel — they contend for the same cargo target directories and the same
# Python reference trees.
#
# Scope notes:
#   * clippy runs with `-D warnings`, so the gate fails on a warning, not just on an error. The
#     feature combinations of `biodivine-lib-io-logical` are all linted: default, no default
#     features, and every feature at once.
#   * the minimum-Rust-version run is a real build with the oldest toolchain the project declares
#     (see `[workspace.package]` in Cargo.toml), not a version-string check.
#   * rustdoc runs with warnings denied, so a broken link or a missing documentation on a public
#     item fails the gate.
#   * the release-mode test gates (the corpus tier) run in release: the corpus round-trip test of
#     `biodivine-lib-io-logical` compares update functions as BDDs over corpus models whose
#     expression lines reach a megabyte, which takes tens of minutes in a debug build and about
#     two minutes in release. The fast tier runs the corpus-unset variant of every suite: the
#     corpus suites self-skip and the fixture suites run.
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

MSRV="1.95.0"

# --- the lock: the gates run sequentially, never two verifies at once --------------------------
LOCK="/tmp/biodivine-lib-io-logical-verify.lock"
exec 9>"$LOCK"
if ! flock -n 9; then
    printf '!!! another verification run holds %s\n' "$LOCK" >&2
    printf '    gates run sequentially; and never run this verification and the BMA\n' >&2
    printf '    library'"'"'s in parallel (shared cargo targets).\n' >&2
    exit 1
fi

failures=0
run() {
    printf '\n$ %s\n' "$*"
    local started=$SECONDS
    "$@"
    local status=$?
    printf -- '-> exit %s in %ss\n' "$status" "$((SECONDS - started))"
    if [ "$status" -ne 0 ]; then
        failures=$((failures + 1))
        printf '!!! FAILED: %s\n' "$*"
    fi
    return 0
}

printf '=== environment\n'
rustc --version
cargo --version
if rustc "+$MSRV" --version >/dev/null 2>&1; then
    rustc "+$MSRV" --version
else
    printf 'toolchain %s is not installed\n' "$MSRV"
fi

# The tiers that read the corpus require it to be present: a corpus tier that skips its corpus
# suites vacuously is not a passed corpus tier.
corpus_present() {
    if [ -z "${BIODIVINE_CORPUS:-}" ]; then
        printf '\n!!! the %s tier needs the corpus: set BIODIVINE_CORPUS=/path/to/corpus\n' "$1"
        exit 1
    fi
    if [ ! -d "$BIODIVINE_CORPUS" ]; then
        printf '\n!!! BIODIVINE_CORPUS=%s is not a directory\n' "$BIODIVINE_CORPUS"
        exit 1
    fi
    local maboss="${BIODIVINE_MABOSS:-/sandbox/reference/MaBoSS}"
    if [ ! -d "$maboss" ]; then
        printf '\n!!! the MaBoSS reference tree is not at %s\n' "$maboss"
        exit 1
    fi
}

# The fast tier is hermetic: the corpus suites and the reference suites self-skip, whatever the
# environment holds. (BIODIVEINE_MABOSS stays: the MaBoSS crate'"'"'s own debug suite reads the
# reference tree at its default path, as it always has.)
strip_corpus_env() {
    unset BIODIVINE_CORPUS
    unset TABULARQUAL_REQUIRE GINSIM_REQUIRE MABOSS_REQUIRE BMA_REQUIRE
    unset CONVERSION_MATRIX_REQUIRE CONVERSION_MATRIX_FULL
}

TIER="${1:-verify}"

# ---------------------------------------------------------------------------------------------
# The fast tier: what every change runs.
# ---------------------------------------------------------------------------------------------
run_fast_tier() {
    strip_corpus_env
    printf '=== tier: verify (fast) — formatting, lints, debug tests, MSRV, documentation\n'

    # --- format and lint -----------------------------------------------------------------------
    run cargo fmt --check
    run cargo clippy --workspace --all-targets -- -D warnings
    run cargo clippy -p biodivine-lib-io-logical --no-default-features --all-targets -- -D warnings
    run cargo clippy -p biodivine-lib-io-logical --all-features --all-targets -- -D warnings
    # Each Boolean format feature on its own: a helper used by only one of them must be gated on that
    # feature, or the single-feature build carries dead code and fails.
    run cargo clippy -p biodivine-lib-io-logical --no-default-features --features aeon --all-targets -- -D warnings
    run cargo clippy -p biodivine-lib-io-logical --no-default-features --features bnet --all-targets -- -D warnings
    run cargo clippy -p biodivine-lib-io-logical --no-default-features --features booleannet --all-targets -- -D warnings
    # The SBML converter on its own, for the same reason.
    run cargo clippy -p biodivine-lib-io-logical --no-default-features --features sbml --all-targets -- -D warnings
    # The TabularQual converter on its own, for the same reason.
    run cargo clippy -p biodivine-lib-io-logical --no-default-features --features tabular-qual --all-targets -- -D warnings
    # The XLSX form of TabularQual on its own: it pulls the TabularQual crate with its `xlsx` feature.
    run cargo clippy -p biodivine-lib-io-logical --no-default-features --features xlsx --all-targets -- -D warnings
    # The GINsim feature on its own, for the same reason: the converter module of the feature must
    # lint without the default features, and the gate keeps the feature from silently becoming a
    # surface that compiles to nothing.
    run cargo clippy -p biodivine-lib-io-logical --no-default-features --features ginsim --all-targets -- -D warnings
    # The GINsim feature together with the SBML feature: the GINsim corpus comparison reads GINsim'"'"'s
    # own SBML exports, so the two features are tested together, and the single-feature lint above
    # must not be the only one the converter passes.
    run cargo clippy -p biodivine-lib-io-logical --no-default-features --features ginsim,sbml --all-targets -- -D warnings
    run cargo clippy -p biodivine-lib-io-logical --no-default-features --features maboss --all-targets -- -D warnings
    run cargo clippy -p biodivine-lib-io-logical --no-default-features --features bma --all-targets -- -D warnings
    run cargo clippy -p biodivine-lib-io-tabular-qual --all-features --all-targets -- -D warnings
    # The py-sys crate: the same three configurations as the library — default, no default
    # features, and every feature at once (its acceptance test needs the `sbml` path).
    run cargo clippy -p biodivine-lib-io-logical-py-sys --all-targets -- -D warnings
    run cargo clippy -p biodivine-lib-io-logical-py-sys --no-default-features --all-targets -- -D warnings
    run cargo clippy -p biodivine-lib-io-logical-py-sys --all-features --all-targets -- -D warnings
    # The `param-bn` feature of the BMA crate stays out of the graph of this crate: the path
    # dependency carries `default-features = false`, and these two assertions hold it — the `bma`
    # feature on its own and the default build both show no `param-bn` node.
    run bash -c '! cargo tree -p biodivine-lib-io-logical --features bma | grep -q param-bn'
    run bash -c '! cargo tree -p biodivine-lib-io-logical | grep -q param-bn'

    # --- the debug test suites: the corpus suites self-skip (the corpus is unset above) --------
    run cargo test --workspace
    run cargo test -p biodivine-lib-io-tabular-qual
    run cargo test -p biodivine-lib-io-tabular-qual --all-features
    run cargo test -p biodivine-lib-io-logical --no-default-features
    # The suites behind the default-off features, with the corpus unset: the fixture tests run,
    # the corpus suites self-skip with a printed message. These run in release, not debug: a
    # debug build walks the deep-condition fixtures of the converters at a tenth of the speed
    # (measured: the SBML fixture suite alone took four minutes in debug, against seconds in
    # release), and the release artifacts of these feature combinations are the ones the corpus
    # tier's gates use, so the warm run shares one cache.
    run cargo test -p biodivine-lib-io-logical --features sbml --release
    run cargo test -p biodivine-lib-io-logical --features tabular-qual,sbml --release
    run cargo test -p biodivine-lib-io-logical --features ginsim,sbml --release
    run cargo test -p biodivine-lib-io-logical --features maboss --release
    run cargo test -p biodivine-lib-io-logical --features bma --release
    run cargo test -p biodivine-lib-io-maboss
    # The bindings' tests: the acceptance test of the SBML path needs the `sbml` feature, so this
    # runs every test with every feature at once. The GIL test sizes its input for a debug build
    # (its discrimination needs the parse to outlast the probe's timeout); it passes either way in
    # release, which is why it stays in the debug suites.
    run cargo test -p biodivine-lib-io-logical-py-sys --all-features

    # --- minimum supported Rust version (a real build) -----------------------------------------
    if rustc "+$MSRV" --version >/dev/null 2>&1; then
        run cargo "+$MSRV" check --workspace --all-targets
        run cargo "+$MSRV" check -p biodivine-lib-io-logical --all-features --all-targets
        # The `xlsx` feature of the TabularQual crate is off by default, so the workspace run above
        # does not build `calamine` or `rust_xlsxwriter`; this one does (both build on 1.95.0, so no
        # version is pinned — see the run'"'"'s `decisions.md`).
        run cargo "+$MSRV" check -p biodivine-lib-io-tabular-qual --all-features --all-targets
        # The GINsim crate builds on 1.95.0 with its dependencies (`biodivine-lib-xml-dom` and its
        # `parking_lot`/`quick-xml`/`cancel-this`, and `zip`); the `--all-features` run above already
        # builds it through the `ginsim` feature, and this one builds it directly.
        run cargo "+$MSRV" check -p biodivine-lib-io-ginsim --all-targets
        # The MaBoSS crate builds on 1.95.0: it has no dependencies beyond the shared expression
        # layer, and its expression parser is a loop over explicit stacks on every toolchain.
        run cargo "+$MSRV" check -p biodivine-lib-io-maboss --all-targets
        # The py-sys crate builds on 1.95.0 too: PyO3 0.29 declares 1.83 as its floor, and the
        # wrapper crates it links (the SBML and XML DOM ones) keep the same floor.
        run cargo "+$MSRV" check -p biodivine-lib-io-logical-py-sys --all-features --all-targets
        # The BMA crate is a path dependency outside this workspace and an optional one at that, so
        # no gate here can select its features directly; the `--all-features` run above builds it
        # through the `bma` feature of `biodivine-lib-io-logical`, which uses it with its default
        # features off — the configuration that keeps `biodivine-lib-param-bn` out of the graph.
    else
        printf '\n!!! toolchain %s is not installed: cannot verify the declared MSRV\n' "$MSRV"
        failures=$((failures + 1))
    fi

    # --- documentation -------------------------------------------------------------------------
    run env RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace
    run env RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p biodivine-lib-io-logical --all-features
}

# ---------------------------------------------------------------------------------------------
# The corpus tier: every corpus-gated suite with its REQUIRE flag set, the release-mode converter
# and corpus suites, and the conversion matrix in its default mode.
# ---------------------------------------------------------------------------------------------
run_matrix_gate() {
    # The conversion matrix: every ordered pair of the eight formats over the stratified cohorts of
    # real models (the corpus'"'"'s Boolean subset, all 51 multi-valued SBML models, all GINsim models,
    # the MaBoSS reference models that convert), with the update functions checked after every
    # conversion round and every refusal asserted by its code. It needs every feature at once, the
    # corpus and the MaBoSS reference tree; `CONVERSION_MATRIX_REQUIRE=1` turns a self-skip into a
    # failure, so the gate proves execution. Without `CONVERSION_MATRIX_FULL` the matrix runs its
    # default mode: every first-round conversion and comparison, the second round on a deterministic
    # sample of the pairs, and the models the measured work time excludes left out (the full mode
    # and the per-format corpus suites cover them). In release: the matrix is the heaviest suite of
    # this repository (the round trips re-derive every model and the comparisons walk deep
    # conditions); the measured runtimes per cohort are recorded in the run'"'"'s notes. `--nocapture`
    # so the per-pair tally is in the log.
    run env CONVERSION_MATRIX_REQUIRE=1 BIODIVINE_MABOSS="${BIODIVINE_MABOSS:-/sandbox/reference/MaBoSS}" cargo test -p biodivine-lib-io-logical --all-features --release --test conversion_matrix -- --nocapture
}

run_corpus_tier() {
    corpus_present "$TIER"
    printf '=== tier: verify-corpus — the corpus-gated suites (REQUIRE flags set) and the matrix, default mode\n'

    # The interoperation suite with the reference implementation of TabularQual. It skips with a
    # printed message when no interpreter imports `tabularqual` (portability), but a self-skipped
    # acceptance test is not a passed test, so this gate runs it with `TABULARQUAL_REQUIRE=1`: there
    # the suite fails when the reference is absent instead of skipping. The reference is
    # `tabularqual` 0.1.7 (MIT), installed by `notes/setup.sh` into `/sandbox/notes/venv`, which the
    # suite finds on its own; `TABULARQUAL_PYTHON` points it elsewhere.
    run env TABULARQUAL_REQUIRE=1 cargo test -p biodivine-lib-io-tabular-qual --features xlsx --test xlsx_reference

    # GINsim: the model crate and its corpus suite. The suite reads every GINsim model of the corpus
    # and asserts that every warning it produces is an explained one; a self-skipped acceptance test
    # is not a passed test, so this gate runs it with `GINSIM_REQUIRE=1`, which turns the skip into a
    # failure. Unlike the corpus suites of `biodivine-lib-io-logical` (which skip with a printed
    # message when `BIODIVINE_CORPUS` is unset), this gate therefore requires the corpus. In
    # release: the walk reads 86 archives and re-reads every entry of each. `--nocapture` so the
    # counts the corpus walk reports (models read, the shapes it asserts, the warned models) are in
    # the log.
    run env GINSIM_REQUIRE=1 cargo test -p biodivine-lib-io-ginsim --release -- --nocapture

    # The workspace in release: the corpus round-trip test of `biodivine-lib-io-logical` compares
    # update functions as BDDs over corpus models whose expression lines reach a megabyte, which
    # takes tens of minutes in a debug build and about two minutes in release.
    run cargo test --workspace --release

    # The SBML suites need the `sbml` feature, which is off by default and therefore left off by
    # both gates above: without this line `tests/sbml_convert.rs` and `tests/sbml_corpus.rs`
    # compile to zero tests and the acceptance-critical checks they carry (all 285 corpus models
    # against their `.aeon` versions, the 51 multivalued round trips, the validation of every
    # export) never run. The default features stay on, so the `.aeon` side of the corpus
    # comparison is available; the run repeats the other io-logical tests, which is cheap
    # compared with the corpus checks it exists for.
    run cargo test -p biodivine-lib-io-logical --features sbml --release
    # The TabularQual suites need the `tabular-qual` feature (and the annotation round trip needs
    # `sbml` as well): both are off by default, so both gates above compile `tests/tabular_qual_convert.rs`
    # to zero tests. This gate runs them together with the SBML suites; the run repeats the other
    # io-logical tests, which is cheap compared with the checks it exists for.
    run cargo test -p biodivine-lib-io-logical --features tabular-qual,sbml --release
    # The comparison with the reference implementation of TabularQual (the suite above does not
    # enable the `xlsx` feature the comparison needs). Like the reference suite of the format
    # crate it skips with a printed message when no interpreter imports `tabularqual`, and
    # `TABULARQUAL_REQUIRE=1` turns that skip into a failure; the corpus suite runs when
    # `BIODIVINE_CORPUS` is set and skips with a printed message when it is not. In release: the
    # reference'"'"'s reader is slow on the corpus'"'"'s deepest models, and the comparison walks deep
    # condition trees, which the test runs on a thread with a large stack. `--nocapture` so the
    # per-set counts the run reports (models compared, asserted paths, problems) are in the log.
    run env TABULARQUAL_REQUIRE=1 cargo test -p biodivine-lib-io-logical --features tabular-qual,xlsx --release --test tabular_qual_reference -- --nocapture
    # The GINsim suites: the fixture tests of the converter, and — with `GINSIM_REQUIRE=1`, which
    # turns the self-skip into a failure — the corpus tests of `tests/ginsim_corpus.rs` (the 86-model
    # round trip, the comparison with GINsim'"'"'s own SBML exports of the 49 models that hold one, and
    # the Boolean-encoding comparison against the booleanised exports of the 50 that hold one). The
    # features are off by default, so the two gates above compile the suites to zero tests. In
    # release: the corpus comparison evaluates the functions of up to a million states per variable
    # and builds BDDs over the booleanised models. `--nocapture` so the counts the corpus walk
    # reports (models converted, ids renamed, bits compared, exclusions) are in the log.
    run cargo test -p biodivine-lib-io-logical --features ginsim,sbml --release
    run env GINSIM_REQUIRE=1 cargo test -p biodivine-lib-io-logical --features ginsim,sbml --release --test ginsim_corpus -- --nocapture

    # MaBoSS: the reference-tree suite and the converter suites. A self-skipped acceptance test is
    # not a passed test, so the gates run with `MABOSS_REQUIRE=1`, which turns the skip into a
    # failure. The reference-tree suite reads every `.bnd` and `.cfg` file of the MaBoSS reference
    # repository (`BIODIVINE_MABOSS`, default the clone `notes/setup.sh` makes at
    # `/sandbox/reference/MaBoSS`) and asserts that each one parses and round trips, or is one of
    # the files it lists with its exact reason. The corpus suite needs `BIODIVINE_CORPUS`. In
    # release: the corpus round trip re-derives every model, and the models with up to twenty
    # variables run the derivation'"'"'s zero tests over a million states. `--nocapture` so the
    # per-model outcomes and the counts are in the log.
    run env MABOSS_REQUIRE=1 BIODIVINE_MABOSS="${BIODIVINE_MABOSS:-/sandbox/reference/MaBoSS}" cargo test -p biodivine-lib-io-maboss --test reference_tree -- --nocapture
    run cargo test -p biodivine-lib-io-logical --features maboss --release --test maboss_convert
    run env MABOSS_REQUIRE=1 BIODIVINE_MABOSS="${BIODIVINE_MABOSS:-/sandbox/reference/MaBoSS}" cargo test -p biodivine-lib-io-logical --features maboss --release --test maboss_reference -- --nocapture
    run env MABOSS_REQUIRE=1 cargo test -p biodivine-lib-io-logical --features maboss --release --test maboss_corpus -- --nocapture

    # BMA: the converter behind the `bma` feature of `biodivine-lib-io-logical`, and its corpus
    # acceptance test. The corpus suite self-skips with a printed message when `BIODIVINE_CORPUS`
    # is unset, and `BMA_REQUIRE=1` turns the skip into a failure, so the gate proves execution.
    # In release: the 285 models are read, their function tables evaluated within the converter'"'"'s
    # limits and compared as BDDs with their `.aeon` versions, and the deepest formula of the
    # corpus nests ten thousand groups, which the run handles on a large-stack thread.
    # `--nocapture` so the counts are in the log.
    run cargo test -p biodivine-lib-io-logical --features bma --release --test bma_convert
    run cargo test -p biodivine-lib-io-logical --features bma --release --doc
    run env BMA_REQUIRE=1 cargo test -p biodivine-lib-io-logical --features bma,aeon --release --test bma_corpus -- --nocapture

    # The conversion matrix, default mode.
    run_matrix_gate
}

# ---------------------------------------------------------------------------------------------
# Dispatch
# ---------------------------------------------------------------------------------------------
case "$TIER" in
    verify|fast)
        run_fast_tier
        ;;
    corpus)
        run_corpus_tier
        ;;
    matrix)
        corpus_present "$TIER"
        printf '=== tier: verify-matrix — the conversion matrix, default mode\n'
        run_matrix_gate
        ;;
    full)
        corpus_present "$TIER"
        printf '=== tier: verify-full — every gate, the matrix in full mode\n'
        # The original gate list, plus the gates of the py-sys crate that joined the workspace
        # afterwards; the one change to the original gates is the matrix gate'"'"'s
        # CONVERSION_MATRIX_FULL=1 (see below), which makes this the only tier that runs the
        # matrix in full mode.
        # --- format and lint --------------------------------------------------------------------------
        run cargo fmt --check
        run cargo clippy --workspace --all-targets -- -D warnings
        run cargo clippy -p biodivine-lib-io-logical --no-default-features --all-targets -- -D warnings
        run cargo clippy -p biodivine-lib-io-logical --all-features --all-targets -- -D warnings
        # Each Boolean format feature on its own: a helper used by only one of them must be gated on that
        # feature, or the single-feature build carries dead code and fails.
        run cargo clippy -p biodivine-lib-io-logical --no-default-features --features aeon --all-targets -- -D warnings
        run cargo clippy -p biodivine-lib-io-logical --no-default-features --features bnet --all-targets -- -D warnings
        run cargo clippy -p biodivine-lib-io-logical --no-default-features --features booleannet --all-targets -- -D warnings
        # The SBML converter on its own, for the same reason.
        run cargo clippy -p biodivine-lib-io-logical --no-default-features --features sbml --all-targets -- -D warnings
        # The TabularQual converter on its own, for the same reason.
        run cargo clippy -p biodivine-lib-io-logical --no-default-features --features tabular-qual --all-targets -- -D warnings
        # The XLSX form of TabularQual on its own: it pulls the TabularQual crate with its `xlsx` feature.
        run cargo clippy -p biodivine-lib-io-logical --no-default-features --features xlsx --all-targets -- -D warnings
        # The GINsim feature on its own, for the same reason: the converter module of the feature must
        # lint without the default features, and the gate keeps the feature from silently becoming a
        # surface that compiles to nothing.
        run cargo clippy -p biodivine-lib-io-logical --no-default-features --features ginsim --all-targets -- -D warnings
        # The GINsim feature together with the SBML feature: the GINsim corpus comparison reads GINsim'"'"'s
        # own SBML exports, so the two features are tested together, and the single-feature lint above
        # must not be the only one the converter passes.
        run cargo clippy -p biodivine-lib-io-logical --no-default-features --features ginsim,sbml --all-targets -- -D warnings

        # --- the format crates that are not workspace-default members of io-logical -------------------
        # TabularQual: the CSV model crate. It is a workspace member, so the gates above already lint,
        # build and test it with its default features; the gates below make its feature matrix explicit:
        # the default surface (the CSV form) and every feature at once (the `xlsx` feature, which is
        # empty until the XLSX support lands and must not silently become a surface that compiles to
        # zero tests).
        run cargo clippy -p biodivine-lib-io-tabular-qual --all-features --all-targets -- -D warnings
        # The py-sys crate: the same three configurations as the library — default, no default
        # features, and every feature at once (its acceptance test needs the `sbml` path).
        run cargo clippy -p biodivine-lib-io-logical-py-sys --all-targets -- -D warnings
        run cargo clippy -p biodivine-lib-io-logical-py-sys --no-default-features --all-targets -- -D warnings
        run cargo clippy -p biodivine-lib-io-logical-py-sys --all-features --all-targets -- -D warnings
        run cargo test -p biodivine-lib-io-tabular-qual
        run cargo test -p biodivine-lib-io-tabular-qual --all-features
        # The interoperation suite with the reference implementation of TabularQual. It skips with a
        # printed message when no interpreter imports `tabularqual` (portability), but a self-skipped
        # acceptance test is not a passed test, so this gate runs it with `TABULARQUAL_REQUIRE=1`: there
        # the suite fails when the reference is absent instead of skipping. The reference is
        # `tabularqual` 0.1.7 (MIT), installed by `notes/setup.sh` into `/sandbox/notes/venv`, which the
        # suite finds on its own; `TABULARQUAL_PYTHON` points it elsewhere.
        run env TABULARQUAL_REQUIRE=1 cargo test -p biodivine-lib-io-tabular-qual --features xlsx --test xlsx_reference

        # GINsim: the model crate and its corpus suite. The suite reads every GINsim model of the corpus
        # and asserts that every warning it produces is an explained one; a self-skipped acceptance test
        # is not a passed test, so this gate runs it with `GINSIM_REQUIRE=1`, which turns the skip into a
        # failure. Unlike the corpus suites of `biodivine-lib-io-logical` (which skip with a printed
        # message when `BIODIVINE_CORPUS` is unset), this gate therefore requires the corpus: run
        # `BIODIVINE_CORPUS=... make verify`. In release: the walk reads 86 archives and re-reads every
        # entry of each. `--nocapture` so the counts the corpus walk reports (models read, the shapes it
        # asserts, the warned models) are in the log.
        run env GINSIM_REQUIRE=1 cargo test -p biodivine-lib-io-ginsim --release -- --nocapture

        # --- tests ------------------------------------------------------------------------------------
        run cargo test --workspace --release
        run cargo test -p biodivine-lib-io-logical --no-default-features
        # The SBML suites need the `sbml` feature, which is off by default and therefore left off by
        # both gates above: without this line `tests/sbml_convert.rs` and `tests/sbml_corpus.rs`
        # compile to zero tests and the acceptance-critical checks they carry (all 285 corpus models
        # against their `.aeon` versions, the 51 multivalued round trips, the validation of every
        # export) never run. The default features stay on, so the `.aeon` side of the corpus
        # comparison is available; the run repeats the other io-logical tests, which is cheap
        # compared with the corpus checks it exists for.
        run cargo test -p biodivine-lib-io-logical --features sbml --release
        # The TabularQual suites need the `tabular-qual` feature (and the annotation round trip needs
        # `sbml` as well): both are off by default, so both gates above compile `tests/tabular_qual_convert.rs`
        # to zero tests. This gate runs them together with the SBML suites; the run repeats the other
        # io-logical tests, which is cheap compared with the checks it exists for.
        run cargo test -p biodivine-lib-io-logical --features tabular-qual,sbml --release
        # The comparison with the reference implementation of TabularQual (the suite above does not
        # enable the `xlsx` feature the comparison needs). Like the reference suite of the format
        # crate it skips with a printed message when no interpreter imports `tabularqual`, and
        # `TABULARQUAL_REQUIRE=1` turns that skip into a failure; the corpus suite runs when
        # `BIODIVINE_CORPUS` is set (as in `BIODIVINE_CORPUS=... make verify`) and skips with a
        # printed message when it is not. In release: the reference'"'"'s reader is slow on the corpus'"'"'s
        # deepest models, and the comparison walks deep condition trees, which the test runs on a
        # thread with a large stack. `--nocapture` so the per-set counts the run reports
        # (models compared, asserted paths, problems) are in the log.
        run env TABULARQUAL_REQUIRE=1 cargo test -p biodivine-lib-io-logical --features tabular-qual,xlsx --release --test tabular_qual_reference -- --nocapture
        # The GINsim suites: the fixture tests of the converter, and — with `GINSIM_REQUIRE=1`, which
        # turns the self-skip into a failure — the corpus tests of `tests/ginsim_corpus.rs` (the 86-model
        # round trip, the comparison with GINsim'"'"'s own SBML exports of the 49 models that hold one, and
        # the Boolean-encoding comparison against the booleanised exports of the 50 that hold one). The
        # features are off by default, so the two gates above compile the suites to zero tests. In
        # release: the corpus comparison evaluates the functions of up to a million states per variable
        # and builds BDDs over the booleanised models. `--nocapture` so the counts the corpus walk
        # reports (models converted, ids renamed, bits compared, exclusions) are in the log.
        run cargo test -p biodivine-lib-io-logical --features ginsim,sbml --release
        run env GINSIM_REQUIRE=1 cargo test -p biodivine-lib-io-logical --features ginsim,sbml --release --test ginsim_corpus -- --nocapture

        # MaBoSS: the model crate and its reference-tree suite. The crate is a workspace member, so the
        # gates above already lint, build and test it; the gates below make its feature wiring explicit
        # (the `maboss` feature of `biodivine-lib-io-logical` must lint on its own, or the feature could
        # silently become a surface that compiles to nothing) and run the acceptance test against the
        # reference implementation. That suite reads every `.bnd` and `.cfg` file of the MaBoSS reference
        # repository and asserts that each one parses and round trips, or is one of the files it lists
        # with its exact reason (the two copies of `p53_Mdm2.bnd` that are not valid UTF-8, the five
        # error fixtures the reference itself refuses, the three configuration files of the population
        # models). A self-skipped acceptance test is not a passed test, so this gate runs it with
        # `MABOSS_REQUIRE=1`, which turns the skip into a failure, and it requires the tree: it reads
        # `BIODIVINE_MABOSS`, defaulting to the clone `notes/setup.sh` makes at `/sandbox/reference/MaBoSS`
        # (the reference repository lives outside this workspace; the choice is recorded in the run'"'"'s
        # `decisions.md`). The suite asserts the file counts (at least 45 `.bnd` and 76 `.cfg`), so a run
        # that finds none fails. `--nocapture` so the per-tree counts are in the log.
        run cargo clippy -p biodivine-lib-io-logical --no-default-features --features maboss --all-targets -- -D warnings
        run cargo test -p biodivine-lib-io-maboss
        # The bindings' tests: the acceptance test of the SBML path needs the `sbml` feature, so this
        # runs every test with every feature at once. The GIL test sizes its input for a debug build
        # (its discrimination needs the parse to outlast the probe's timeout); it passes either way in
        # release, which is why it stays in the debug suites.
        run cargo test -p biodivine-lib-io-logical-py-sys --all-features
        run env MABOSS_REQUIRE=1 BIODIVINE_MABOSS="${BIODIVINE_MABOSS:-/sandbox/reference/MaBoSS}" cargo test -p biodivine-lib-io-maboss --test reference_tree -- --nocapture

        # MaBoSS converter: the fixture tests, the acceptance test over the 45 `.bnd` files of the
        # reference tree, and the corpus round trip. The `maboss` feature is off by default, so the test
        # gates above compile the three suites to zero tests; these run them. The reference-tree and the
        # corpus suites self-skip with a printed message when their data is absent, and `MABOSS_REQUIRE=1`
        # turns a skip into a failure, so the gate proves execution; the corpus suite needs
        # `BIODIVINE_CORPUS` (run `BIODIVINE_CORPUS=... make verify`). In release: the corpus round trip
        # re-derives every model, and the models with up to twenty variables run the derivation'"'"'s zero
        # tests over a million states. `--nocapture` so the per-model outcomes and the counts are in the
        # log.
        run cargo test -p biodivine-lib-io-logical --features maboss --release --test maboss_convert
        run env MABOSS_REQUIRE=1 BIODIVINE_MABOSS="${BIODIVINE_MABOSS:-/sandbox/reference/MaBoSS}" cargo test -p biodivine-lib-io-logical --features maboss --release --test maboss_reference -- --nocapture
        run env MABOSS_REQUIRE=1 cargo test -p biodivine-lib-io-logical --features maboss --release --test maboss_corpus -- --nocapture

        # BMA: the converter behind the `bma` feature of `biodivine-lib-io-logical`, and its corpus
        # acceptance test. The feature is off by default, so the test gates above compile the suites to
        # zero tests; these run them. The corpus suite self-skips with a printed message when
        # `BIODIVINE_CORPUS` is unset, and `BMA_REQUIRE=1` turns the skip into a failure, so the gate
        # proves execution; it needs the corpus (run `BIODIVINE_CORPUS=... make verify`). In release: the
        # 285 models are read, their function tables evaluated within the converter'"'"'s limits and compared
        # as BDDs with their `.aeon` versions, and the deepest formula of the corpus nests ten thousand
        # groups, which the run handles on a large-stack thread. `--nocapture` so the counts are in the
        # log.
        run cargo clippy -p biodivine-lib-io-logical --no-default-features --features bma --all-targets -- -D warnings
        run cargo test -p biodivine-lib-io-logical --features bma --release --test bma_convert
        run cargo test -p biodivine-lib-io-logical --features bma --release --doc
        run env BMA_REQUIRE=1 cargo test -p biodivine-lib-io-logical --features bma,aeon --release --test bma_corpus -- --nocapture
        # The `param-bn` feature of the BMA crate stays out of the graph of this crate: the path
        # dependency carries `default-features = false`, and these two assertions hold it — the `bma`
        # feature on its own and the default build both show no `param-bn` node.
        run bash -c '! cargo tree -p biodivine-lib-io-logical --features bma | grep -q param-bn'
        run bash -c '! cargo tree -p biodivine-lib-io-logical | grep -q param-bn'

        # The conversion matrix: every ordered pair of the eight formats over the stratified cohorts of
        # real models (the corpus'"'"'s Boolean subset, all 51 multi-valued SBML models, all GINsim models,
        # the MaBoSS reference models that convert), with the update functions checked after every
        # conversion round and every refusal asserted by its code. It needs every feature at once, the
        # corpus and the MaBoSS reference tree; `CONVERSION_MATRIX_REQUIRE=1` turns a self-skip into a
        # failure, so the gate proves execution. `CONVERSION_MATRIX_FULL=1` runs the full mode — every
        # one of the 56 pairs of every model, both rounds — which is what this tier is for and no other
        # tier does. In release: the matrix is the heaviest suite of this repository (the round trips
        # re-derive every model and the comparisons walk deep conditions); the measured runtimes per
        # cohort are recorded in the run'"'"'s notes. `--nocapture` so the per-pair tally is in the log.
        run env CONVERSION_MATRIX_FULL=1 CONVERSION_MATRIX_REQUIRE=1 BIODIVINE_MABOSS="${BIODIVINE_MABOSS:-/sandbox/reference/MaBoSS}" cargo test -p biodivine-lib-io-logical --all-features --release --test conversion_matrix -- --nocapture

        # --- minimum supported Rust version (a real build) ----------------------------------------------
        if rustc "+$MSRV" --version >/dev/null 2>&1; then
            run cargo "+$MSRV" check --workspace --all-targets
            run cargo "+$MSRV" check -p biodivine-lib-io-logical --all-features --all-targets
            # The `xlsx` feature of the TabularQual crate is off by default, so the workspace run above
            # does not build `calamine` or `rust_xlsxwriter`; this one does (both build on 1.95.0, so no
            # version is pinned — see the run'"'"'s `decisions.md`).
            run cargo "+$MSRV" check -p biodivine-lib-io-tabular-qual --all-features --all-targets
            # The GINsim crate builds on 1.95.0 with its dependencies (`biodivine-lib-xml-dom` and its
            # `parking_lot`/`quick-xml`/`cancel-this`, and `zip`); the `--all-features` run above already
            # builds it through the `ginsim` feature, and this one builds it directly.
            run cargo "+$MSRV" check -p biodivine-lib-io-ginsim --all-targets
            # The MaBoSS crate builds on 1.95.0: it has no dependencies beyond the shared expression
            # layer, and its expression parser is a loop over explicit stacks on every toolchain.
            run cargo "+$MSRV" check -p biodivine-lib-io-maboss --all-targets
            # The py-sys crate builds on 1.95.0 too: PyO3 0.29 declares 1.83 as its floor, and the
            # wrapper crates it links (the SBML and XML DOM ones) keep the same floor.
            run cargo "+$MSRV" check -p biodivine-lib-io-logical-py-sys --all-features --all-targets
            # The BMA crate is a path dependency outside this workspace and an optional one at that, so
            # no gate here can select its features directly; the `--all-features` run above builds it
            # through the `bma` feature of `biodivine-lib-io-logical`, which uses it with its default
            # features off — the configuration that keeps `biodivine-lib-param-bn` out of the graph.
        else
            printf '\n!!! toolchain %s is not installed: cannot verify the declared MSRV\n' "$MSRV"
            failures=$((failures + 1))
        fi

        # --- documentation ------------------------------------------------------------------------------
        run env RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace
        run env RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p biodivine-lib-io-logical --all-features
        ;;
    *)
        printf 'usage: scripts/verify.sh [verify|corpus|matrix|full]\n' >&2
        exit 2
        ;;
esac

printf '\n=== summary (tier: %s)\n' "$TIER"
if [ "$failures" -eq 0 ]; then
    echo "all gates passed"
else
    echo "$failures gate(s) failed"
fi
exit "$failures"
