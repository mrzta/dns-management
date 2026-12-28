#!/bin/sh
# Tries to sneak fake secrets past the hooks, in throwaway repos.   sh .githooks/test.sh
here=$(cd "$(dirname "$0")" && pwd); T=$(mktemp -d); trap 'rm -rf "$T"' EXIT; failed=0
git init -q --bare "$T/public.git"; git init -q --bare "$T/private.git"; git init -q -b main "$T/repo"; cd "$T/repo" || exit 1
mkdir .githooks && cp "$here"/scan.sh "$here"/pre-commit "$here"/pre-push .githooks/
git config core.hooksPath .githooks; git config core.autocrlf false; git config user.email t@example.com; git config user.name t
git remote add origin "$T/public.git"; git remote add backup "$T/private.git"
printf 'privatezone-abc.example\n' > .git/info/private-words
R=$(printf 'aB3%.0s' 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16); FAKE="cfut_$R"; HEX=$(printf '%s' "$R" | sed 's/B/b/g' | cut -c1-37); TOKEN40=$(printf '%s' "$R" | cut -c1-40)
check() { # expected, name, command...
  want=$1; name=$2; shift 2
  if "$@" > "$T/log" 2>&1; then got=allowed; else got=blocked; fi
  if grep -qF -e "$FAKE" -e "$HEX" -e "$TOKEN40" "$T/log"; then name="$name (LEAKED THE VALUE)"; got=leak; fi
  if [ "$got" = "$want" ]; then echo "ok    $name: $got"; else echo "FAIL  $name: $got"; cat "$T/log"; failed=1; fi
}
# Each case gets its own copy of the repo, so several can run at once.
n=0
file() { # name, description, content as printf arguments...
  n=$((n + 1)); mkdir "$T/case$n"; name=$1; what=$2; shift 2; printf "$@" > "$T/case$n/content"; set -- "$name" "$what"
  (cp -r "$T/repo" "$T/case$n/repo"; cd "$T/case$n/repo" || exit 1; T="$T/case$n"
   mkdir -p "$(dirname "$1")"; cp "$T/content" "$1"; git add -f -- "$1"; check blocked "$2" git commit -qm x; [ "$failed" = 0 ] || touch "$T/failed") &
  [ $((n % 4)) = 0 ] && wait
}
echo hello > a.txt; git add .; check allowed "clean commit" git commit -qm clean; check allowed "clean push" git push -q origin main
file cfkey.txt "cfkey.txt" 'x\n'
file .env ".env" 'x\n'
file "my key.txt" "key.txt by name" 'x\n'
file clé.pfx "accented file name" 'x\n'
file backups/é.json "zone backup folder" 'x\n'
file c.rs "token in code" "t = '%s'\n" "$FAKE"
file notes "older Global API Key" '%s\n' "$HEX"
file n "X-Auth-Key header" 'X-Auth-Key: %s\n' "$HEX"
file n "Bearer header" 'Authorization: Bearer %s\n' "$TOKEN40"
file n "older token alone in a file" '%s\r\n' "$TOKEN40"
file n "token in a UTF-16 file" "\\377\\376$(printf '%s' "$FAKE" | sed 's/./&\\000/g')"
file "example.com 2026.txt" "exported zone" ';;\n;; Domain:     example.com.\n'
file n "private domain in other case" 'see PrivateZone-ABC.example\n'
wait; ls "$T"/case*/failed > /dev/null 2>&1 && failed=1
printf '%s\n' "$(printf '%040d' 0 | tr 0 -)" "da39a3ee5e6b4b0d3255bfef95601890afd80709" "expected '-----BEGIN PRIVATE KEY-----'" > ok.txt; git add ok.txt; check allowed "lines that only look similar" git commit -qm ok
git worktree add -q "$T/tree" -b side; echo plainlegacykey-0123456789 > cfkey.txt; echo "k = plainlegacykey-0123456789" > "$T/tree/b.txt"
(cd "$T/tree" && git add b.txt && git commit -qm x > "$T/log" 2>&1) && { echo "FAIL  exact key, from a worktree"; failed=1; } || echo "ok    exact key, from a worktree: blocked"; rm cfkey.txt
echo "$FAKE" > s; git add s; git commit -qnm add; git rm -q s; git commit -qnm remove
check blocked "secret removed in a later commit" git push -q origin main
git push -q --no-verify backup main; check blocked "secret already on another remote" git push -q origin main
git reset -q --hard origin/main; git tag -a v1 -m "$FAKE"; check blocked "secret in a tag message" git push -q origin v1
git commit -q --allow-empty -m "for privatezone-abc.example"; check blocked "private word in a commit message" git push -q origin main
[ "$failed" = 0 ] && echo "All hook checks passed."; exit "$failed"
