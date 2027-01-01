#!/usr/bin/env bash
# CI guards: every tracked source file is at most 250 lines, and every crate forbids unsafe code.
set -euo pipefail
limit=250
offenders=0
while IFS= read -r file; do
  lines=$(wc -l < "$file" | tr -d '[:space:]')
  if [ "$lines" -gt "$limit" ]; then
    echo "::error file=${file}::${file} has ${lines} lines (limit ${limit})"
    offenders=$((offenders + 1))
  fi
done < <(git ls-files '*.rs' '*.mjs' '*.sh' '*.yml' '*.md' ':!:CHANGELOG.md')
for lib in $(git ls-files 'crates/*/src/lib.rs'); do
  grep -q '^#!\[forbid(unsafe_code)\]' "$lib" || { echo "::error file=${lib}::missing #![forbid(unsafe_code)]"; offenders=$((offenders + 1)); }
done
if git grep -n -w 'unsafe' -- 'crates/*.rs' | grep -v 'forbid(unsafe_code)\|unsafe_code = "forbid"'; then
  echo "::error::the word unsafe appears in crate sources"; offenders=$((offenders + 1))
fi
bash scripts/check-pins.sh || offenders=$((offenders + 1))
[ "$offenders" -eq 0 ] || { echo "${offenders} guard failure(s)"; exit 1; }
echo "guards: all clear"
