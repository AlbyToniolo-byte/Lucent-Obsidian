#!/usr/bin/env bash
# What an automatic release would publish: writes version, publish and notes to $GITHUB_OUTPUT (release.yml).
# Stdin: the tags that already have a release, drafts included, one per line. A version already there is left alone
# (a manual draft too), so an ordinary merge that does not raise the version in Cargo.toml publishes nothing.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(tr -d '\r' < Cargo.toml | sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\([0-9][0-9.]*\)"$/\1/p')
[ -n "$version" ] || { echo "no version in Cargo.toml" >&2; exit 1; }
echo "version=$version" >> "$GITHUB_OUTPUT"
released=$(cat)
if grep -qxF "v$version" <<< "$released"; then
  echo "v$version already has a release: nothing to publish"
  echo "publish=false" >> "$GITHUB_OUTPUT"
  exit 0
fi
notes=$(tr -d '\r' < CHANGELOG.md | awk -v h="## $version" '$0 == h { on = 1; next } /^## / { on = 0 } on && NF')
[ -n "$notes" ] || { echo "CHANGELOG.md has no section ## $version" >&2; exit 1; }
end="end-$(od -An -N8 -tx8 /dev/urandom | tr -d ' ')"
{ echo "publish=true"; echo "notes<<$end"; echo "$notes"; echo "$end"; } >> "$GITHUB_OUTPUT"
echo "v$version will be published"
