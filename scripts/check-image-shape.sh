#!/bin/sh
# check-image-shape.sh REPO DIGEST PAIRS REVISION: each platform of the index
# DIGEST holds what packaging/ghcr/Dockerfile makes of a release at the commit
# REVISION, and nothing that runs besides podssh (T-1393). check-image.sh
# compares the binary alone, which is not enough to attest an image later.
set -eu

repo=$1
digest=$2
pairs=$3
revision=$4
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

docker buildx imagetools inspect "$repo@$digest" --raw > "$work/index"

while read -r platform _; do
    own=$(jq -r --arg p "$platform" '.manifests[]
        | select(([.platform.os, .platform.architecture, .platform.variant] | map(select(. != null)) | join("/")) == $p)
        | .digest' "$work/index")
    case "$own" in
        sha256:*) ;;
        *) echo "$repo@$digest has no $platform" >&2; exit 1 ;;
    esac
    id=$(docker create -q --platform "$platform" "$repo@$own")
    docker export "$id" > "$work/fs.tar"
    docker image inspect "$(docker inspect --format '{{.Image}}' "$id")" > "$work/image"
    docker rm "$id" > /dev/null
    jq -e --arg r "$revision" '.[0].Config
        | .Entrypoint == ["/usr/local/bin/podssh"] and .Cmd == ["--help"] and .User == "65534:65534"
          and .WorkingDir == "/home/podssh" and .Labels["org.opencontainers.image.revision"] == $r
          and ([.Env[] | select((startswith("PATH=") or . == "HOME=/home/podssh" or . == "TMPDIR=/tmp") | not)] == [])' \
        "$work/image" > /dev/null || { echo "$platform of $repo@$digest has another config than its Dockerfile gives" >&2; exit 1; }
    # Docker's own empty files and its link etc/mtab are in each export.
    tar -tvf "$work/fs.tar" > "$work/list"
    other=$(awk '{ t = substr($1, 1, 1) }
        t == "d" { next }
        t == "-" && ($3 == 0 || $6 == "usr/local/bin/podssh") { next }
        t == "l" && $6 == "etc/mtab" { next }
        { print $6 }' "$work/list" | tr '\n' ' ')
    test -z "$other" || { echo "$platform of $repo@$digest holds more than podssh: $other" >&2; exit 1; }
    echo "ok   $platform, $own: the config and the files of its Dockerfile, at $revision"
done < "$pairs"
