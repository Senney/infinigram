#!/bin/bash
# Updates the newest published version of the same kind to the build that was just made, as installed copies will do.
# Usage: VERSION=<the build's> installer/test/last-release.sh Infinigram-Setup- .exe    (or: Infinigram- .dmg)
# Needs GH_TOKEN and GITHUB_REPOSITORY, and what `node installer/build.mjs --updater` made in installer/dist.
set -euo pipefail
name=$1 end=$2 dist=installer/dist
new="$dist/$name$VERSION$end"
releases=$(gh api "repos/$GITHUB_REPOSITORY/releases?per_page=100" \
  --jq '.[] | select(.draft | not) | [.tag_name, .assets[].name] | join(" ")')
found=$(node installer/previous.mjs "$VERSION" "$end" <<< "$releases")
if [ -n "$found" ]; then
  echo "From $found"
  gh release download "${found% *}" --repo "$GITHUB_REPOSITORY" --pattern "${found#* }" --dir "$dist/last"
  old="$dist/last/${found#* }"
else
  # The first of its kind has nothing to come from, so it is updated to a newer build made only for that.
  if [[ $VERSION == *-dev.* ]]; then newer=99.0.0-dev.1798192800000; else newer=99.0.0; fi
  INFINIGRAM_RELEASE=1 INFINIGRAM_VERSION="$newer" node installer/build.mjs --skip-page --out "$dist/newer"
  old=$new new="$dist/newer/$name$newer$end"
fi
updater=$dist/update
[ "$end" = .exe ] && updater+=.exe
node installer/test/update.mjs "$old" "$new" "$updater"
