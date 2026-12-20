#!/usr/bin/env bash
# The test coverage of the workspace: which lines the tests run (cargo-llvm-cov).
# Subcommands:
#   (none), run   run the tests as the pre-commit hook does, with coverage, then the reports
#   report        make the reports again from the last run
#   open          open the HTML report
#
# The tests run with --no-fail-fast, so that a failed test does not stop the run; the
# command then ends with an error after the reports. With the original game files in
# binary/, the tests that are ignored by default run too, but not the benchmark.
#
# The reports go into target/llvm-cov/: html/index.html (each line), lcov.info (for an
# editor) and summary.json. The terminal shows the lines of each crate and the total.
# The instrumented build is in target/llvm-cov-target/, apart from the usual build.
set -euo pipefail

root="${PROJECT_ROOT:?enter the development shell from the project root}"
out="$root/target/llvm-cov"
cd "$root"

run() {
  local extra=() status=0
  if [ -f binary/desktop.da_ ] && [ -f binary/deskadv.ex_ ]; then
    extra=(--include-ignored --skip benchmark)
  fi
  cargo llvm-cov clean --workspace
  cargo llvm-cov --no-report --workspace --no-fail-fast -- "${extra[@]}" || status=$?
  report
  if [ "$status" -ne 0 ]; then
    echo "da-coverage: tests failed (exit $status); the reports show the run up to then" >&2
  fi
  return "$status"
}

report() {
  mkdir -p "$out"
  cargo llvm-cov report --html --output-dir "$out"
  cargo llvm-cov report --lcov --output-path "$out/lcov.info"
  cargo llvm-cov report --json --summary-only --output-path "$out/summary.json"
  summary
  echo "da-coverage: HTML report in $out/html/index.html (da-coverage open)"
}

# The lines of each crate, most lines first, then the total. Files out of the workspace
# (the standard library) do not count.
summary() {
  jq -r --arg root "$root/" '
    def percent: if .lines == 0 then 100 else (1000 * .covered / .lines | floor) / 10 end;
    [.data[0].files[]
      | select(.filename | startswith($root))
      | {crate: (.filename | ltrimstr($root) | split("/")[0:2] | join("/")),
         lines: .summary.lines.count, covered: .summary.lines.covered}]
    | (group_by(.crate)
        | map({crate: .[0].crate, lines: (map(.lines) | add), covered: (map(.covered) | add)})
        | sort_by(-.lines)
        | .[]
        | [.crate, .lines, .covered, percent]),
      ({crate: "total", lines: (map(.lines) | add), covered: (map(.covered) | add)}
        | [.crate, .lines, .covered, percent])
    | @tsv' "$out/summary.json" |
    awk -F '\t' '
      BEGIN { printf "%-28s %8s %8s %7s\n", "crate", "lines", "covered", "percent" }
      { printf "%-28s %8d %8d %6.1f%%\n", $1, $2, $3, $4 }'
}

case "${1:-run}" in
  run) run ;;
  report) report ;;
  open)
    [ -f "$out/html/index.html" ] || { echo "da-coverage: no report yet; run da-coverage" >&2; exit 1; }
    open "$out/html/index.html" 2>/dev/null || xdg-open "$out/html/index.html"
    ;;
  *)
    sed -n '2,6p' "$0" >&2
    exit 2
    ;;
esac
