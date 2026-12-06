fn main() {
    #[cfg(target_os = "windows")]
    {
        let manifest_dir = std::path::PathBuf::from(
            std::env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR is set by Cargo"),
        );
        let dav1d_dll = manifest_dir.join("../../third_party/dav1d/dav1d.dll");
        println!("cargo:rerun-if-changed={}", dav1d_dll.display());

        let out_dir =
            std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR is set by Cargo"));
        // Cargo versions differ in how many directories lie under build/.
        // Stage the DLL beside the executable, one level above build/.
        let executable_dir = out_dir
            .ancestors()
            .find(|path| path.file_name() == Some(std::ffi::OsStr::new("build")))
            .and_then(std::path::Path::parent)
            .expect("OUT_DIR is under the target profile build directory");
        let destination = executable_dir.join("dav1d.dll");
        std::fs::copy(&dav1d_dll, &destination).unwrap_or_else(|error| {
            panic!(
                "failed to copy {} to {}: {error}",
                dav1d_dll.display(),
                destination.display()
            )
        });

        let mut res = winres::WindowsResource::new();
        println!("cargo:rerun-if-changed=assets/icon.ico");
        res.set_icon("assets/icon.ico");
        res.compile().expect("winres compile failed");
    }
}
