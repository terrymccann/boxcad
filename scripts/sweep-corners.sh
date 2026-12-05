#!/usr/bin/env bash
# Sweep the command-line tool over corners between turned walls: the corner of
# every regular box from three sides to twelve, in several thicknesses, wall
# heights and clearances.
#
#   scripts/sweep-corners.sh                 print the counts
#   scripts/sweep-corners.sh --record FILE   also write one line per run to FILE
#   scripts/sweep-corners.sh --check FILE    compare with a record made earlier
#
# For each run it makes ten corners with `corners`, then runs `info`,
# `outlines` and `export`, and fingerprints the three outputs as
# scripts/sweep.sh does. No record is kept in the repository until the test
# corners have been cut and the rule for finger length is settled.
set -euo pipefail

mode="count"
file=""
case "${1:-}" in
  --record) mode="record"; file="${2:?--record needs a file}" ;;
  --check) mode="check"; file="${2:?--check needs a file}" ;;
  "") ;;
  *) echo "usage: scripts/sweep-corners.sh [--record FILE | --check FILE]" >&2; exit 1 ;;
esac

cd "$(dirname "$0")/.."
cargo build --release --quiet -p boxcad-cli
cli="$PWD/target/release/boxcad-cli"

# The angle inside the corner of a regular box with 3, 4, ... 12 sides.
angles="60,90,108,120,128.5714285714,135,140,144,147.2727272727,150"
thicknesses=(1.5 3 4.3 6 9)
heights=(20 40 80 150)
clearances=(0 0.1 -0.05)

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
record="$work/record.txt"
reasons="$work/reasons.txt"
: > "$record"
: > "$reasons"

if command -v sha256sum >/dev/null; then hash() { sha256sum | cut -d' ' -f1; }; else hash() { shasum -a 256 | cut -d' ' -f1; }; fi

runs=0 failed=0 joints=0 butts=0
for thickness in "${thicknesses[@]}"; do
  for height in "${heights[@]}"; do
    for clearance in "${clearances[@]}"; do
      key="t$thickness height$height clearance$clearance"
      runs=$((runs + 1))
      dir="$work/run"
      rm -rf "$dir" && mkdir "$dir"
      if ! (cd "$dir" && "$cli" corners corners.boxcad --angles "$angles" --height "$height" --length 60 --thickness "$thickness" --clearance "$clearance" > /dev/null 2> made.err \
            && "$cli" info corners.boxcad > info.txt 2> info.err \
            && "$cli" outlines corners.boxcad > outlines.txt 2> outlines.err \
            && "$cli" export corners.boxcad cut.svg > export.txt 2> export.err); then
        failed=$((failed + 1))
        echo "$key FAILED $(cat "$dir"/*.err 2>/dev/null | tr '\n' ' ')" >> "$record"
        continue
      fi
      run_joints=$(grep -c ' mm long, ' "$dir/info.txt" || true)
      run_butts=$(grep -c ' mm long, butt' "$dir/info.txt" || true)
      joints=$((joints + run_joints))
      butts=$((butts + run_butts))
      grep -A1 ' mm long, butt' "$dir/info.txt" | grep -v ' mm long, \|^--$' | sed 's/^ *//' >> "$reasons" || true
      print=$( (cat "$dir/info.txt" "$dir/outlines.txt" "$dir/export.err"; for svg in "$dir"/cut*.svg; do echo "$(basename "$svg")"; cat "$svg"; done) | hash)
      echo "$key joints$run_joints butt$run_butts $print" >> "$record"
    done
  done
done

echo "$runs runs of 10 corners, $failed failed"
echo "$joints joints, $butts made as butt joints"
if [ -s "$reasons" ]; then
  echo "Why joints fell back to butt:"
  sort "$reasons" | uniq -c | sort -rn | sed 's/^/  /'
fi

case "$mode" in
  record)
    cp "$record" "$file"
    echo "Recorded in $file"
    ;;
  check)
    if diff -q "$file" "$record" > /dev/null; then
      echo "Same as $file: all $runs runs are cut exactly as recorded"
    else
      echo "DIFFERENT from $file:"
      diff "$file" "$record" | grep '^>' | head -5 | sed 's/^> /  /'
      exit 1
    fi
    ;;
esac
[ "$failed" -eq 0 ]
