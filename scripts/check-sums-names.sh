#!/bin/sh
# check-sums-names.sh DIR: DIR holds the files of a release. SHA256SUMS names
# each of them once, and no other file, but for itself and its signature
# (T-1424).
set -eu
export LC_ALL=C

dir=$1
sums="$dir/SHA256SUMS"
test -s "$sums" || { echo "no SHA256SUMS in $dir" >&2; exit 1; }
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# Each name that `gh release create DIR/*` would publish.
for f in "$dir"/*; do
    case ${f##*/} in
        SHA256SUMS | SHA256SUMS.sigstore.json) continue ;;
    esac
    test -f "$f" || { echo "${f##*/} is not a file" >&2; exit 1; }
    printf '%s\n' "${f##*/}"
done | sort > "$work/files"
sed -n 's/^[0-9a-f]\{64\} [ *]//p' "$sums" | sort > "$work/names"

lines=$(wc -l < "$sums")
names=$(wc -l < "$work/names")
test "$lines" -eq "$names" || { echo "SHA256SUMS has a line that names no file" >&2; exit 1; }
twice=$(uniq -d "$work/names" | tr '\n' ' ')
test -z "$twice" || { echo "SHA256SUMS names twice: $twice" >&2; exit 1; }
unnamed=$(comm -23 "$work/files" "$work/names" | tr '\n' ' ')
gone=$(comm -13 "$work/files" "$work/names" | tr '\n' ' ')
test -z "$unnamed" || echo "no line in SHA256SUMS: $unnamed" >&2
test -z "$gone" || echo "a line in SHA256SUMS and no file: $gone" >&2
test -z "$unnamed$gone" || exit 1
echo "ok   SHA256SUMS names each of the $names files"
