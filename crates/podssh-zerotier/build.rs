//! ZeroTierOne's core (`vendor/zerotier-node`, MPL-2.0), compiled as C++17
//! into a static library of this crate, with no service and no OS layer but
//! `osdep/OSUtils.cpp`, as `objects.mk`'s `CORE_OBJS` lists it; optimized in
//! each profile, as an identity's memory-hard hash takes seconds unoptimized.

use std::path::PathBuf;

fn main() {
    // The road is Unix's alone (`src/lib.rs`): no core to build elsewhere.
    if std::env::var_os("CARGO_CFG_UNIX").is_none() {
        return;
    }
    // The directory of this run, not of the build of this script: one build
    // of it serves each checkout (worktrees) that shares the target.
    let here = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"));
    let root = here.join("../../vendor/zerotier-node");
    let mut build = cc::Build::new();
    build.cpp(true).std("c++17").opt_level(2).warnings(false).define("NDEBUG", None).define("ZT_NO_PEER_METRICS", None);
    // The core reads no JSON; only the service does.
    build.define("OMIT_JSON_SUPPORT", None);
    // GCC on aarch64 calls libgcc's helpers for each atomic (outline atomics,
    // `__aarch64_ldadd4_sync`), which a static link with Rust's runtime does
    // not carry: the instructions inline instead.
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("aarch64") {
        build.flag_if_supported("-mno-outline-atomics");
    }
    // Clang (zig's, for cargo-zigbuild) inlines the AVX-512 intrinsics of the
    // core's VAES path only with `evex512`; the path runs only where the CPU
    // has it, as the core checks at run time.
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86_64") {
        build.flag_if_supported("-mevex512");
    }
    build.include(root.join("ext/prometheus-cpp-lite-1.0/core/include"));
    build.include(root.join("ext/prometheus-cpp-lite-1.0/simpleapi/include"));
    let mut files: Vec<_> = std::fs::read_dir(root.join("node"))
        .expect("vendor/zerotier-node/node")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "cpp"))
        .collect();
    files.push(root.join("osdep/OSUtils.cpp"));
    files.sort();
    // podssh's own calls over the core (`src/shim.cpp`), and an identity of
    // a seed (`src/seed.cpp`, the core's own steps).
    files.push(here.join("src/shim.cpp"));
    files.push(here.join("src/seed.cpp"));
    build.include(&root);
    // Each header of the tree too: a change of one (a patch of the vendored
    // tree) builds the core again, which the sources alone would not tell.
    println!("cargo:rerun-if-changed={}", root.display());
    for file in &files {
        println!("cargo:rerun-if-changed={}", file.display());
        build.file(file);
    }
    build.compile("zerotiercore");
}
