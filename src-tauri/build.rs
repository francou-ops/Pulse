fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        println!("cargo:rustc-link-arg=-Wl,-z,max-page-size=16384");
        // oboe/cpal require the Android NDK C++ runtime (c++_shared).
        // CRITICAL: Put the API 24 directory BEFORE the parent sysroot dir so
        // the linker resolves libc.so (dynamic Bionic) instead of libc.a (static)!
        if let Ok(ndk_home) = std::env::var("NDK_HOME") {
            let arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
            let triple_dir = match arch.as_str() {
                "aarch64" => "aarch64-linux-android",
                "arm" => "arm-linux-androideabi",
                "x86_64" => "x86_64-linux-android",
                "x86" => "i686-linux-android",
                _ => "aarch64-linux-android",
            };
            let host_tag = if cfg!(target_os = "macos") {
                "darwin-x86_64"
            } else {
                "linux-x86_64"
            };
            let base = format!(
                "{ndk_home}/toolchains/llvm/prebuilt/{host_tag}/sysroot/usr/lib/{triple_dir}"
            );
            // API-level dir first (contains dynamic libc.so, libm.so, libdl.so)
            println!("cargo:rustc-link-search=native={base}/24");
            // Parent dir second (contains libc++_shared.so)
            println!("cargo:rustc-link-search=native={base}");
        }
        println!("cargo:rustc-link-lib=dylib=c++_shared");
    }
    tauri_build::build()
}
