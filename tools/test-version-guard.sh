#!/usr/bin/env bash
#
# Asks the part of build-apk.sh that guards the version numbers what it lets through. Nothing is built.
# It works in a new folder under TMPDIR, which stays there.

set -euo pipefail

TOOLS="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
AT="$(mktemp -d "${TMPDIR:-/tmp}/version-guard.XXXXXX")"
{
    echo 'set -euo pipefail; die() { echo "ERROR: $*" >&2; exit 1; }; DIAG=0; REPO=$1'
    sed -n '/^VERSION="\$(sed/,/^\[ -z "\$USED" \]/p' "$TOOLS/build-apk.sh"
} > "$AT/guard.sh"
grep -q 'is not a new number' "$AT/guard.sh" || { echo "the guard is no longer where this looks for it"; exit 1; }

WRONG=0
# try builds|stops VERSION ROW...: what it does with this number in Cargo.toml and these rows in the list. A stop has to say why.
try() {
    local want=$1 version=$2 dir said is=builds; shift 2
    dir="$(mktemp -d "$AT/case.XXXX")"; mkdir "$dir/docs"
    printf '[workspace.package]\nversion = "%s"\n' "$version" > "$dir/Cargo.toml"
    { echo '| Number | Commit | App |'; echo '|---|---|---|'; [ $# = 0 ] || printf '| %s | normal |\n' "$@"; } > "$dir/docs/versions.md"
    # With a repository of its own above it, or the one around this folder would be asked.
    git -C "$dir" init -q
    said="$(bash "$AT/guard.sh" "$dir" 2>&1)" || is=stops
    [ $is = stops ] && [[ "$said" != "ERROR: "* ]] && is="stops without a word"
    [ "$is" = "$want" ] || { WRONG=$((WRONG + 1)); echo "$version, with '$*' in the list: $is, and it should be: $want. $said"; }
}

try builds 0.2.0 '0.1.0 | 887b77a'
try builds 0.10.0 '0.9.0 | 887b77a'
try builds 1.0.0 '0.999.999 | 887b77a'
try stops 0.1.0 '0.1.0 | 887b77a'
try stops 0.0.9 '0.1.0 | 887b77a'
try stops 0.9.0 '0.10.0 | 887b77a' '0.2.0 | 88cf3d7'
try stops 0.2.9 '0.2.10 | 887b77a'
# The same version once more, if that is asked for; never a lower one.
export AGAIN=1
try builds 0.1.0 '0.1.0 | 887b77a'
try stops 0.1.0 '0.1.0 | 887b77a' '0.2.0 | 88cf3d7'
try stops 0.0.9 '0.1.0 | 887b77a'
unset AGAIN
# Rows that cannot be read.
for row in '**0.2.0** | 887b77a' '`0.2.0` | 887b77a' 'v0.2.0 | 887b77a' '0.2 | 887b77a' '0.2.0-test | 887b77a' '0.2.0 | ' '0.2.0 | today'; do
    try stops 0.3.0 "$row"
done
try stops 0.2.0
# Numbers that are none.
for version in 0.2 0.1000.0 0.08.0 0.3.0-rc1 ''; do try stops "$version" '0.1.0 | 887b77a'; done

[ $WRONG = 0 ] && echo "the guard lets through what it should, and nothing else"
exit $(( WRONG > 0 ))
