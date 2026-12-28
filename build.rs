fn main() {
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=dependencies/assets/icons/icon.ico");
        let mut res = winresource::WindowsResource::new();
        // GPUI's Windows backend loads icon resource ID 1 for WNDCLASSW.hIcon.
        res.set_icon_with_id("dependencies/assets/icons/icon.ico", "1");
        res.compile()
            .expect("failed to compile Windows icon resource");
    }
}
