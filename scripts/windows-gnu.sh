#!/bin/sh
# windows-gnu.sh CARGO-VERB ARGS...: cargo for x86_64-pc-windows-gnu on Linux, as
#   sh scripts/windows-gnu.sh build --release --locked -p podssh-cli
# A program for tests; the releases are MSVC builds of GitHub's runners.
#
# GNU ld before binutils 2.44, which Ubuntu 24.04 has, adds the load address to
# the offsets of thread-local variables, and the program crashes at each start
# on Windows, but not in Wine (scripts/check-pe-relocs.py). So clang links here
# with the lld that comes with rustc; without clang it is mingw's gcc and its
# ld. Each program that a run links is checked, whoever linked it.
set -eu
target=x86_64-pc-windows-gnu
here=$(cd "$(dirname "$0")" && pwd)
[ $# -gt 0 ] || { sed -n '2,3p' "$0" >&2; exit 64; }
verb=$1
shift

lld=$(rustc --print sysroot)/lib/rustlib/$(rustc -vV | sed -n 's/^host: //p')/bin/gcc-ld/ld.lld
if command -v clang >/dev/null 2>&1 && [ -x "$lld" ]; then
    export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=clang
    export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS="-C link-arg=--target=x86_64-w64-mingw32 -C link-arg=-fuse-ld=$lld"
    echo "windows-gnu: clang links with rustc's lld" >&2
else
    echo "windows-gnu: no clang here: mingw's gcc links, with $(x86_64-w64-mingw32-ld --version | head -n 1)" >&2
fi
# aws-lc's assembly for Windows, as it comes, so that no nasm is needed.
export AWS_LC_SYS_PREBUILT_NASM="${AWS_LC_SYS_PREBUILT_NASM:-1}"

stamp=$(mktemp)
trap 'rm -f "$stamp"' EXIT
cargo "$verb" --target "$target" "$@"

out=${CARGO_TARGET_DIR:-$here/../target}/$target
[ -d "$out" ] || exit 0
# Cargo names a program twice, by one file: each is checked once.
find "$out" -name '*.exe' -newer "$stamp" -not -path '*build-script*' -exec python3 "$here/check-pe-relocs.py" {} +
