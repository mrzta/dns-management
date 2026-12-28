#!/bin/sh
# Finds secrets and private data. Prints where a match is, never the value.
#   scan.sh staged | commit <sha> | tag <sha> | dir <path>
# Extra private words (domains, emails) go in .git/info/private-words, one per
# line. That file lives inside .git, so it can never be committed.
set -u
root=$(git rev-parse --show-toplevel) || exit 2
main=$(git worktree list --porcelain | sed -n '1s/^worktree //p')
words=$(git rev-parse --git-path info/private-words) || exit 2
temp=$(mktemp -d) || exit 2
trap 'rm -rf "$temp"' EXIT

BAD_NAMES='(^|/)(cfkey[^/]*|\.env|\.env\.[^/]*|[^/]*\.(key|pem|pfx|p12)|([^/]*[-_. ])?(key|token|secret)s?\.txt)$|(^|/)backups/|\.zone\.txt$'
OK_NAMES='(^|/)\.env\.example$'
Q="[\"']"
SECRETS="cf(ut|at|k)_[A-Za-z0-9_-]{20,}"
SECRETS="$SECRETS|CLOUDFLARE_API_(TOKEN|KEY)[[:space:]]*[=:][[:space:]]*.?[A-Za-z0-9_-]{20,}"
SECRETS="$SECRETS|X-Auth-Key$Q?[[:space:]]*[:=,][[:space:]]*$Q?[A-Za-z0-9_-]{20,}"
SECRETS="$SECRETS|Bearer[[:space:]]+[A-Za-z0-9_-]{30,}"
SECRETS="$SECRETS|(^|[^0-9A-Za-z])[0-9a-f]{37}([^0-9A-Za-z]|\$)"
# A quoted mention of a key header, as in an error message, isn't a key.
SECRETS="$SECRETS|-----BEGIN [A-Z ]*PRIVATE KEY-----([^\"']|\$)"
ZONE_EXPORT='^;; Domain:[[:space:]]'
LONE_TOKEN="^[[:space:]]*$Q?[A-Za-z0-9_-]{40}$Q?[[:space:]]*\$"

literals() {
  for f in "$root"/cfkey* "$root/.env" "$main"/cfkey* "$main/.env"; do
    if [ -f "$f" ]; then cat "$f"; echo; fi
  done | tr -d '\r' | sed -e 's/^\xEF\xBB\xBF//' -e '/^[[:space:]]*#/d' \
    -e 's/^[A-Za-z_][A-Za-z0-9_]*=//' -e "s/^[\"' ]*//" -e "s/[\"' ]*\$//" | awk 'length >= 8' | sort -u
  if [ -f "$words" ]; then tr -d '\r' < "$words" | awk 'length >= 4'; fi
}
LITERALS=$(literals)
found=0

report() { # label, matches
  if [ -n "$2" ]; then
    found=1
    printf '%s\n' "$2" | sort -u | sed "s|^|  $1: |" >&2
  fi
}

broken() { echo "Secret scan failed to run; blocking to be safe." >&2; exit 2; }

# Patterns go in through stdin, so the key never shows up in the list of running programs.
search() { # label, grep options, patterns
  out=$(printf '%s\n' "$3" | LC_ALL=C grep -rl $2 -f - .); code=$?
  if [ "$code" -gt 1 ]; then broken; fi
  report "$1" "$out"
}

# Scans the current folder. Most checks run twice: for plain text, and for the
# UTF-16 text that Windows tools write and that sits inside .exe and .dll files.
scan_here() {
  report "private file" "$(find . -type f | grep -iE "$BAD_NAMES" | grep -ivE "$OK_NAMES")"
  search "looks like a secret" -aE "$SECRETS"
  search "looks like a secret" -aP 'c\x00f\x00(u\x00t|a\x00t|k)\x00_\x00([A-Za-z0-9_-]\x00){20,}|(?<![0-9A-Za-z]\x00)([0-9a-f]\x00){37}(?![0-9A-Za-z]\x00)'
  search "exported DNS zone" -IE "$ZONE_EXPORT"
  # A line that is nothing but a 40-character token. Dashes and git hashes don't count.
  out=$(printf '%s\n' "$LONE_TOKEN" | LC_ALL=C grep -rIHE -f - . | awk '{ v = $0; sub(/^.*:/, "", v); if (v ~ /[0-9]/ && v ~ /[a-z]/ && v ~ /[A-Z]/) { sub(/:[^:]*$/, ""); print } }')
  report "looks like a secret" "$out"
  if [ -n "$LITERALS" ]; then
    search "your key or a private word" -aiF "$LITERALS"
    wide=$(printf '%s\n' "$LITERALS" | sed -E -e 's/[^A-Za-z0-9]/\\&/g' -e 's/(\\?.)/\1\\x00/g' | paste -sd '|' -)
    search "your key or a private word" -aiP "$wide"
  fi
}

# Scans the files of a commit (or what is staged) exactly as stored, along with a piece of text.
scan_tree() { # what the text is, text, commit or nothing for the staged files
  mkdir -p "$temp/tree"
  if [ -n "${3:-}" ]; then
    export GIT_INDEX_FILE="$temp/index"
    git read-tree "$3" || broken
  fi
  git -c core.autocrlf=false checkout-index -a -f --prefix="$temp/tree/" || broken
  unset GIT_INDEX_FILE
  printf '%s\n' "$2" > "$temp/tree/($1)"
  cd "$temp/tree" && scan_here && cd "$root" || broken
}

cd "$root" || exit 2
case "${1:-}" in
  staged) scan_tree "commit author" "$(git var GIT_AUTHOR_IDENT) $(git var GIT_COMMITTER_IDENT)" ;;
  commit) scan_tree "commit message or author" "$(git log -1 --format='%an %ae %cn %ce%n%B' "$2")" "$2" ;;
  tag)
    mkdir "$temp/tag" && cd "$temp/tag" || broken
    git -C "$root" cat-file tag "$2" > "(tag message)" || broken
    scan_here
    ;;
  dir)
    cd "$2" || broken
    if [ -z "$(find . -type f | head -1)" ]; then echo "Nothing to scan in $2" >&2; exit 2; fi
    scan_here
    ;;
  *) echo "usage: scan.sh staged | commit <sha> | tag <sha> | dir <path>" >&2; exit 2 ;;
esac
exit "$found"
