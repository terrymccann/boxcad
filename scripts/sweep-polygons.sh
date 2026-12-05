#!/usr/bin/env bash
# Sweep the command-line tool over boxes on floors of equal sides: three sides
# to twelve, in several sizes, heights and thicknesses.
#
#   scripts/sweep-polygons.sh                 print the counts
#   scripts/sweep-polygons.sh --record FILE   also write one line per box to FILE
#   scripts/sweep-polygons.sh --check FILE    compare with a record made earlier
#
# For each box it runs `polygon`, `info`, `outlines` and `export`, and
# fingerprints the three outputs as scripts/sweep.sh does. No record is kept
# in the repository until the six-sided box has been cut.
set -euo pipefail

mode="count"
file=""
case "${1:-}" in
  --record) mode="record"; file="${2:?--record needs a file}" ;;
  --check) mode="check"; file="${2:?--check needs a file}" ;;
  "") ;;
  *) echo "usage: scripts/sweep-polygons.sh [--record FILE | --check FILE]" >&2; exit 1 ;;
esac

cd "$(dirname "$0")/.."
cargo build --release --quiet -p boxcad-cli
cli="$PWD/target/release/boxcad-cli"

sides=(3 4 5 6 7 8 9 10 11 12)
# How far each corner of the floor is from its centre, and the box height, in mm.
sizes=("40 30" "80 60" "150 60" "150 120")
thicknesses=(1.5 3 4.3 6)

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
record="$work/record.txt"
reasons="$work/reasons.txt"
: > "$record"
: > "$reasons"

if command -v sha256sum >/dev/null; then hash() { sha256sum | cut -d' ' -f1; }; else hash() { shasum -a 256 | cut -d' ' -f1; }; fi

boxes=0 failed=0 joints=0 butts=0 with_butt=0
for n in "${sides[@]}"; do
  for size in "${sizes[@]}"; do
    read -r radius height <<< "$size"
    for thickness in "${thicknesses[@]}"; do
      key="sides$n radius$radius height$height t$thickness"
      boxes=$((boxes + 1))
      dir="$work/box"
      rm -rf "$dir" && mkdir "$dir"
      if ! (cd "$dir" && "$cli" polygon box.boxcad --sides "$n" --radius "$radius" --height "$height" --thickness "$thickness" > /dev/null 2> made.err \
            && "$cli" info box.boxcad > info.txt 2> info.err \
            && "$cli" outlines box.boxcad > outlines.txt 2> outlines.err \
            && "$cli" export box.boxcad cut.svg > export.txt 2> export.err); then
        failed=$((failed + 1))
        echo "$key FAILED $(cat "$dir"/*.err 2>/dev/null | tr '\n' ' ')" >> "$record"
        continue
      fi
      box_joints=$(grep -c ' mm long, ' "$dir/info.txt" || true)
      box_butts=$(grep -c ' mm long, butt' "$dir/info.txt" || true)
      joints=$((joints + box_joints))
      butts=$((butts + box_butts))
      [ "$box_butts" -gt 0 ] && with_butt=$((with_butt + 1))
      grep -A1 ' mm long, butt' "$dir/info.txt" | grep -v ' mm long, \|^--$' | sed 's/^ *//' >> "$reasons" || true
      print=$( (cat "$dir/info.txt" "$dir/outlines.txt" "$dir/export.err"; for svg in "$dir"/cut*.svg; do echo "$(basename "$svg")"; cat "$svg"; done) | hash)
      echo "$key joints$box_joints butt$box_butts $print" >> "$record"
    done
  done
done

echo "$boxes boxes, $failed failed"
echo "$joints joints, $butts made as butt joints, in $with_butt boxes"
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
      echo "Same as $file: all $boxes boxes are cut exactly as recorded"
    else
      echo "DIFFERENT from $file:"
      diff "$file" "$record" | grep '^>' | head -5 | sed 's/^> /  /'
      exit 1
    fi
    ;;
esac
[ "$failed" -eq 0 ]
