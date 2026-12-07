fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=assets/app.manifest");
    println!("cargo:rerun-if-changed=ui");
    let mut res = winresource::WindowsResource::new();
    // Icon id 1 is what tao's IconExtWindows::from_resource(1) loads.
    res.set_icon_with_id("assets/icon.ico", "1");
    res.set_manifest_file("assets/app.manifest");
    res.set("ProductName", "LightMouse");
    res.set("FileDescription", "LightMouse");
    res.set("ProductVersion", env!("CARGO_PKG_VERSION"));
    res.set("LegalCopyright", "AGPL-3.0-or-later");
    res.compile().expect("resource");
}
