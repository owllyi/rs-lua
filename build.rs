use std::{env, path::PathBuf, process::Command};

fn main() {
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-lib=legacy_stdio_definitions");
    }
    if env::var_os("CARGO_FEATURE_C_API").is_none() {
        return;
    }
    // Native modules loaded by the interpreter resolve Lua C API symbols
    // against the executable, just as they do in the embedding tests.
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        println!("cargo:rustc-link-arg-bin=lua=-Wl,--export-dynamic");
        if env::var_os("CARGO_FEATURE_RUST_API").is_some() {
            println!("cargo:rustc-link-arg-tests=-Wl,--export-dynamic-symbol=lua*");
        }
    }
    println!("cargo:rerun-if-changed=src/c_api/shim");
    println!("cargo:rerun-if-changed=src/c_api/include");
    println!("cargo:rerun-if-env-changed=CC");
    println!("cargo:rerun-if-env-changed=AR");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let obj = out.join("protect.obj");
        let mut cl = Command::new("cl.exe");
        cl.args([
            "/nologo",
            "/std:c11",
            "/O2",
            "/MD",
            "/c",
            "/D_CRT_SECURE_NO_WARNINGS",
            "/Isrc/c_api/include",
        ]);
        if env::var_os("CARGO_FEATURE_RUST_API").is_some() {
            cl.arg("/DRS_LUA_NATIVE");
        }
        assert!(
            cl.arg("src/c_api/shim/protect.c")
                .arg(format!("/Fo{}", obj.display()))
                .status()
                .expect("run tools\\msvc.cmd to initialize Visual Studio")
                .success()
        );
        assert!(
            Command::new("lib.exe")
                .arg("/nologo")
                .arg(format!("/OUT:{}", out.join("protect.lib").display()))
                .arg(obj)
                .status()
                .unwrap()
                .success()
        );
        println!("cargo:rustc-link-search=native={}", out.display());
        println!("cargo:rustc-link-lib=static=protect");
        return;
    }
    let obj = out.join("protect.o");
    let cc = env::var_os("CC").unwrap_or_else(|| "cc".into());
    let ar = env::var_os("AR").unwrap_or_else(|| "ar".into());
    assert!(
        Command::new(cc)
            .args(env::var_os("CARGO_FEATURE_RUST_API").map(|_| "-DRS_LUA_NATIVE"))
            .args([
                "-std=c11",
                "-O2",
                "-fPIC",
                "-Wall",
                "-Wextra",
                "-Werror",
                "-Isrc/c_api/include",
                "-c",
                "src/c_api/shim/protect.c",
                "-o"
            ])
            .arg(&obj)
            .status()
            .unwrap()
            .success()
    );
    assert!(
        Command::new(ar)
            .arg("crs")
            .arg(out.join("libprotect.a"))
            .arg(obj)
            .status()
            .unwrap()
            .success()
    );
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=protect");
}
