fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        // oboe/cpal require the Android NDK C++ runtime.
        // Use c++_shared (official NDK recommendation) instead of static linking
        // to avoid dlopen .init_array SIGSEGV crashes.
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
            println!(
                "cargo:rustc-link-search=native={ndk_home}/toolchains/llvm/prebuilt/{host_tag}/sysroot/usr/lib/{triple_dir}"
            );
        }
        println!("cargo:rustc-link-lib=dylib=c++_shared");
        println!("cargo:rustc-link-lib=dylib=c");
    }
    tauri_build::build()
}
