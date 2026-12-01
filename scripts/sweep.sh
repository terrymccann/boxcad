#!/usr/bin/env bash
# Sweep the command-line tool over 900 boxes and record what each one comes to.
#
#   scripts/sweep.sh                      print the counts
#   scripts/sweep.sh --record FILE        also write one line per box to FILE
#   scripts/sweep.sh --check FILE         compare with a record made earlier
#
# For each box it runs `box`, `info`, `outlines` and `export`. A box's line in
# the record is a fingerprint of all three outputs: every joint and warning,
# every jointed outline to the last digit, and every exported SVG. Two runs
# give the same line only if nothing about that box's cut changed.
#
# The record of main as it stood before phase 2 step 1 is
# scripts/sweep-baseline.txt. A geometry change that is meant to leave these
# boxes alone must pass `scripts/sweep.sh --check scripts/sweep-baseline.txt`.
# A change that is meant to alter them writes a new record, and says why.
set -euo pipefail

mode="count"
file=""
case "${1:-}" in
  --record) mode="record"; file="${2:?--record needs a file}" ;;
  --check) mode="check"; file="${2:?--check needs a file}" ;;
  "") ;;
  *) echo "usage: scripts/sweep.sh [--record FILE | --check FILE]" >&2; exit 1 ;;
esac

cd "$(dirname "$0")/.."
root="$PWD"
cargo build --release --quiet -p boxcad-cli
cli="$root/target/release/boxcad-cli"

# Width, length and height of each box, outside, in mm.
sizes=("60 44 30" "120 90 50" "200 120 80" "300 200 100" "90 250 60")
thicknesses=(1.5 3 4.3 6)
floor_thicknesses=(1.5 2.8 3 6 9)
divider_thicknesses=(1.5 3.2 6)
# Dividers across the box, and dividers crossing those.
dividers=("0 0" "1 0" "2 1")

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
record="$work/record.txt"
reasons="$work/reasons.txt"
: > "$record"
: > "$reasons"

if command -v sha256sum >/dev/null; then hash() { sha256sum | cut -d' ' -f1; }; else hash() { shasum -a 256 | cut -d' ' -f1; }; fi

boxes=0 failed=0 joints=0 butts=0 with_butt=0
for size in "${sizes[@]}"; do
  read -r width length height <<< "$size"
  for thickness in "${thicknesses[@]}"; do
    for floor in "${floor_thicknesses[@]}"; do
      for divider in "${divider_thicknesses[@]}"; do
        for pair in "${dividers[@]}"; do
          read -r across crossing <<< "$pair"
          key="${width}x${length}x${height} t$thickness floor$floor divider$divider dividers$across crossing$crossing"
          boxes=$((boxes + 1))
          dir="$work/box"
          rm -rf "$dir" && mkdir "$dir"
          # Run from inside the folder, so no path that differs between machines is printed.
          if ! (cd "$dir" && "$cli" box box.boxcad --width "$width" --length "$length" --height "$height" --thickness "$thickness" \
                  --floor-thickness "$floor" --divider-thickness "$divider" --dividers "$across" --crossing "$crossing" > /dev/null 2> made.err \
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
          # The line after a butt joint is its reason.
          grep -A1 ' mm long, butt' "$dir/info.txt" | grep -v ' mm long, \|^--$' | sed 's/^ *//' >> "$reasons" || true
          print=$( (cat "$dir/info.txt" "$dir/outlines.txt" "$dir/export.err"; for svg in "$dir"/cut*.svg; do echo "$(basename "$svg")"; cat "$svg"; done) | hash)
          echo "$key joints$box_joints butt$box_butts $print" >> "$record"
        done
      done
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
      changed=$(diff "$file" "$record" | grep -c '^>' || true)
      echo "DIFFERENT from $file: $changed boxes changed. The first few:"
      diff "$file" "$record" | grep '^>' | head -5 | sed 's/^> /  /'
      exit 1
    fi
    ;;
esac
[ "$failed" -eq 0 ]
