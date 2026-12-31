#!/usr/bin/env bash
# Next version and release notes of the browser viewer (@tessera/viewer).
#   scripts/release.sh                  shows the next version and its notes; changes nothing
#   scripts/release.sh --apply [X.Y.Z]  writes the version (computed, or the one given) and CHANGELOG.md; no commit, no tag
#   scripts/release.sh notes [REF]      the notes since the last tag reachable from REF (used by the release workflow)
# While in 0.x: a feature or a breaking change raises the minor number, fixes alone raise the patch number.
# The repositories this one is built from are read too (side by side, with their full history).
set -euo pipefail
cd "$(dirname "$0")/.."

PREFIX='viewer-v'
DEPS=("../tessera-core:Core")
CLIFF=${GIT_CLIFF:-npx --yes git-cliff@2}
LOG=$(mktemp)
trap 'rm -f "$LOG"' EXIT

last_tag() { git describe --tags --abbrev=0 --match "$PREFIX[0-9]*" "$1" 2>/dev/null || true; }

# The commits of a repository that are new since the last release: a range, or HEAD when there was none.
range_of() { # directory, last tag
  if [ -z "$2" ]; then echo HEAD; return; fi
  if [ "$1" = . ]; then echo "$2..HEAD"; return; fi
  local base
  base=$(git -C "$1" rev-list -1 --before="$(git log -1 --format=%cI "$2")" HEAD)
  echo "${base:+$base..}HEAD"
}

notes() { # last tag
  local entry dir title range out
  for entry in ".:" "${DEPS[@]}"; do
    dir=${entry%%:*}
    title=${entry#*:}
    range=$(range_of "$dir" "$1")
    [ -n "$(git -C "$dir" rev-list "$range")" ] || continue
    # git-cliff takes a range or nothing (the whole history), not a single revision
    [ "$range" != HEAD ] || range=
    out=$($CLIFF --config cliff.toml --repository "$dir" --tag-pattern '$^' ${range:+-- "$range"} 2>"$LOG") || { cat "$LOG" >&2; return 1; }
    [ -n "$out" ] || continue
    [ -z "$title" ] || printf '\n### %s\n' "$title"
    printf '%s\n' "$out"
  done
}

if [ "${1:-}" = notes ]; then
  notes "$(last_tag "${2:-HEAD}")" | cat -s
  exit
fi

tag=$(last_tag HEAD)
current=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
if [ -z "$tag" ]; then
  next=$current # the first release takes the version the files already have
else
  log=$(for entry in ".:" "${DEPS[@]}"; do dir=${entry%%:*}; git -C "$dir" log --format='%s%n%b' "$(range_of "$dir" "$tag")"; done)
  IFS=. read -r major minor patch <<<"${tag#"$PREFIX"}"
  if grep -qE '^(feat(\([^)]*\))?!?:|[a-z]+(\([^)]*\))?!:|BREAKING CHANGE:)' <<<"$log"; then
    next=$major.$((minor + 1)).0
  elif grep -qE '^(fix|perf)(\([^)]*\))?:' <<<"$log"; then
    next=$major.$minor.$((patch + 1))
  else
    echo "no feature or fix since $tag: nothing to release" >&2
    exit 1
  fi
fi
[ "${1:-}" = --apply ] && next=${2:-$next}
body=$(notes "$tag" | cat -s)

echo "last release: ${tag:-none}"
echo "next version: $next (tag $PREFIX$next)"
echo
echo "$body"
[ "${1:-}" = --apply ] || exit 0

NEXT=$next perl -pi -e 'if (!$done && s/^version = ".*"/version = "$ENV{NEXT}"/) { $done = 1 }' Cargo.toml
cargo update --workspace --quiet
# the version line alone: the rest of the file keeps its layout
NEXT=$next perl -pi -e 'if (!$done && s/("version":\s*")[^"]*"/$1$ENV{NEXT}"/) { $done = 1 }' web/package.json
NOTES="## $next - $(date +%F)

$body" perl -0pi -e 's/^(# Changelog\n)?/# Changelog\n\n$ENV{NOTES}\n/' CHANGELOG.md
echo
echo "Written. Check the diff and commit it, then: git tag -s $PREFIX$next -m $PREFIX$next && git push origin main $PREFIX$next"
