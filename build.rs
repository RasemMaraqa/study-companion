fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon("assets/icon.ico")
        .set("ProductName", "Study Companion")
        .set("FileDescription", "Study Companion")
        .compile()
        .expect("embed Windows application resources");
}
