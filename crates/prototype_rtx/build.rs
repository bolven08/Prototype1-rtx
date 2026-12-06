use std::env;
use std::path::PathBuf;

fn main() {
    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    if target_arch != "x86" {
        panic!("prototype_rtx must be built for 32-bit x86 (i686-pc-windows-msvc). PROTOTYPE is a 32-bit game.");
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let workspace_root = manifest_dir.parent().unwrap().parent().unwrap();
    let minhook_dir = workspace_root.join("deps").join("minhook");

    println!("cargo:rerun-if-changed=csrc/seh_guard.c");
    println!("cargo:rerun-if-changed={}", minhook_dir.join("src").display());

    cc::Build::new()
        .include(minhook_dir.join("include"))
        .include(minhook_dir.join("src"))
        .file(minhook_dir.join("src").join("buffer.c"))
        .file(minhook_dir.join("src").join("hook.c"))
        .file(minhook_dir.join("src").join("trampoline.c"))
        .file(minhook_dir.join("src").join("hde").join("hde32.c"))
        .file(minhook_dir.join("src").join("hde").join("hde64.c"))
        .file(manifest_dir.join("csrc").join("seh_guard.c"))
        .define("WIN32", None)
        .define("_WINDOWS", None)
        .define("NOMINMAX", None)
        .define("_CRT_SECURE_NO_WARNINGS", None)
        .warnings(false)
        .compile("prototype_rtx_native");

    let dxsdk_dir = env::var("DXSDK_DIR")
        .unwrap_or_else(|_| r"C:\Program Files (x86)\Microsoft DirectX SDK (June 2010)".to_string());
    let dxsdk_lib = PathBuf::from(dxsdk_dir).join("Lib").join("x86");
    println!("cargo:rustc-link-search=native={}", dxsdk_lib.display());

    println!("cargo:rustc-link-lib=d3d9");
    println!("cargo:rustc-link-lib=d3dx9");
    println!("cargo:rustc-link-lib=winmm");
    println!("cargo:rustc-link-lib=bcrypt");
    println!("cargo:rustc-link-lib=user32");

    if env::var("PROFILE").as_deref() == Ok("release") {
        println!("cargo:rustc-link-arg-cdylib=/DEBUG:NONE");
    }
}
