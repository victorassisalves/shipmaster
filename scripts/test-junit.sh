#!/bin/sh
# Runs the workspace tests and writes a JUnit report to the path given as $1.
# Shipcraft calls it as the suite command (`.shipcraft.toml`); extra arguments
# go to cargo-nextest, so a caller can select tests.
set -u
if [ $# -lt 1 ]; then
  echo "usage: scripts/test-junit.sh <junit-path> [nextest arguments]" >&2
  exit 2
fi
out=$1
shift
cd "$(dirname "$0")/.." || exit 2
report=target/nextest/shipcraft/junit.xml
rm -f "$report"
# POC-058 phase 3 (2026-12-22, owner's decision): in the hook only (SHIPCRAFT_STEP=hook,
# Shipcraft 2.100), run only the test binaries of the files in SHIPCRAFT_FILES (a file
# listing the RED's test files, NUL-terminated). `shipcraft red` and `ci` run it all, and
# so does the hook for a file that is not a top-level crates/<crate>/tests/<bin>.rs, or
# with SHIPMASTER_HOOK_FULL=1, the switch to turn this off. PR CI always runs it all.
# Revert: drop this block (one revert of its commit).
sel=""
if [ "${SHIPCRAFT_STEP:-}" = hook ] && [ -n "${SHIPCRAFT_FILES:-}" ] && [ -f "$SHIPCRAFT_FILES" ] && [ "${SHIPMASTER_HOOK_FULL:-}" != 1 ]; then
  sel=$(tr '\000' '\n' < "$SHIPCRAFT_FILES" | awk -v root="$(pwd -P)/" '
    NF == 0 { next }
    { f = $0; if (index(f, root) == 1) f = substr(f, length(root) + 1)
      n = split(f, a, "/")
      if (n != 4 || a[1] != "crates" || a[3] != "tests" || a[4] !~ /^[A-Za-z0-9_-]+\.rs$/) { bad = 1; exit }
      sub(/\.rs$/, "", a[4]); k = a[2] " " a[4]
      if (!(k in seen)) { seen[k] = 1; args = args " -p " a[2] " --test " a[4]
        expr = expr (expr == "" ? "" : " | ") "binary_id(" a[2] "::" a[4] ")" } }
    END { if (bad) print "FULL"; else print args "\n" expr }')
  case $sel in *FULL*) sel="" ;; esac
fi
if [ -n "$sel" ]; then
  # -p and --test build each package's named binaries; -E runs only the locked pairs,
  # since cargo would also take a binary of the same name from another package.
  args=$(printf '%s\n' "$sel" | sed -n 1p)
  expr=$(printf '%s\n' "$sel" | sed -n 2p)
  echo "test-junit: SHIPCRAFT_FILES selects:$args -E '$expr'" >&2
  # shellcheck disable=SC2086
  cargo nextest run $args -E "$expr" --profile shipcraft "$@"
else
  cargo nextest run --workspace --profile shipcraft "$@"
fi
status=$?
if [ -f "$report" ]; then
  mkdir -p "$(dirname "$out")" && cp "$report" "$out" || exit 1
fi
exit $status
