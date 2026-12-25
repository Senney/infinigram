#!/bin/bash
# Puts the files of one system on the release. Whichever system is done first creates the release, and the other one adds
# its files. build.yml runs these one at a time, so that two of them never create it together.
# Usage: VERSION=1.2.3 GITHUB_SHA=... build/publish.sh files/*
set -euo pipefail
tag="v$VERSION"

if ! there=$(gh release view "$tag" --json assets --jq '.assets[].name' 2> error.txt); then
  # Only a missing release may be created. Anything else, such as a lost connection, is a real failure.
  grep -qi 'not found' error.txt || { cat error.txt; exit 1; }
  cat > notes.md <<END
**Windows:** run \`Infinigram-Setup-$VERSION.exe\`. At the warning, choose "More info", then "Run anyway".

**Mac** (Apple and Intel chips): open \`Infinigram-$VERSION.dmg\` and drag Infinigram to Applications. Open it once and dismiss the warning, then go to System Settings, Privacy & Security, and choose "Open Anyway".

The warnings appear because the app is not signed with a paid certificate yet. The two files are added as soon as each is built and tested, so one can come later than the other.
END
  # The release only becomes visible once its files are there.
  gh release create "$tag" "$@" --target "$GITHUB_SHA" --title "Infinigram $VERSION" --notes-file notes.md --generate-notes
  exit
fi
for file in "$@"; do
  # A file that is already out stays as it is: people may be downloading it.
  if grep -qxF "$(basename "$file")" <<< "$there"; then echo "$file is already there"; else gh release upload "$tag" "$file"; fi
done
