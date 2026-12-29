#!/bin/sh
# check-image.sh REPO DIGEST PAIRS: the pushed index DIGEST of REPO holds, for
# each line `PLATFORM FILE` of PAIRS, exactly the binary FILE (T-1393).
#
# Each platform is pulled by the digest of its own manifest, read from the
# index: Docker's classic store keeps one image under one digest, so a second
# platform by the digest of the index ends with "cannot overwrite digest",
# as it did in the tag run of v1.1.0-beta.4. The number of platforms in the
# index is that of PAIRS, so that none is there unchecked.
set -eu

repo=$1
digest=$2
pairs=$3
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

docker buildx imagetools inspect "$repo@$digest" --raw > "$work/index"
got="sha256:$(sha256sum < "$work/index" | cut -d' ' -f1)"
test "$got" = "$digest" || { echo "the index of $repo is $got, not $digest" >&2; exit 1; }
# An attestation of a builder stands in an index as the platform unknown.
platforms=$(jq '[.manifests[] | select(.platform.architecture != "unknown")] | length' "$work/index")
lines=$(wc -l < "$pairs")
test "$platforms" -eq "$lines" || { echo "$repo@$digest has $platforms platforms, for $lines files" >&2; exit 1; }

while read -r platform file; do
    own=$(jq -r --arg p "$platform" '.manifests[]
        | select(([.platform.os, .platform.architecture, .platform.variant] | map(select(. != null)) | join("/")) == $p)
        | .digest' "$work/index")
    case "$own" in
        sha256:*) ;;
        *) echo "$repo@$digest has no $platform" >&2; exit 1 ;;
    esac
    id=$(docker create -q --platform "$platform" "$repo@$own")
    docker cp -q "$id:/usr/local/bin/podssh" "$work/pulled"
    docker rm "$id" > /dev/null
    want=$(sha256sum < "$file" | cut -d' ' -f1)
    got=$(sha256sum < "$work/pulled" | cut -d' ' -f1)
    test "$want" = "$got" || { echo "$platform of $repo@$digest is not $file" >&2; exit 1; }
    echo "ok   $platform, $own: $got, as $file"
done < "$pairs"
