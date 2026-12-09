#!/bin/bash
# Replaces themes/themes.toml with tui-themes' themes.toml at REV (default main), stamped with
# the commit it came from, then runs the theme tests (docs/reference/themes.md). Needs `gh`
# signed in with access to sazonovkirill/tui-themes.
set -euo pipefail
cd "$(dirname "$0")/.."

repo=sazonovkirill/tui-themes
rev=${1:-main}
commit=$(gh api "repos/$repo/commits/$rev" --jq '.sha + " " + (.commit.committer.date | .[:10])')
fresh=$(mktemp themes/themes.toml.XXXXXX)
trap 'rm -f "$fresh"' EXIT
{
  echo "# tui-themes $commit"
  gh api -H 'Accept: application/vnd.github.raw' "repos/$repo/contents/themes.toml?ref=${commit%% *}"
} > "$fresh"
chmod 644 "$fresh"
mv "$fresh" themes/themes.toml
echo "themes/themes.toml is now tui-themes $commit"
cargo test --locked --quiet --lib ui::theme
