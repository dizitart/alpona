//! Gives the Windows program its icon and version. GPUI adds the manifest. Does nothing for other systems.
fn main() {
    println!("cargo:rerun-if-changed=../../packaging/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut r = winresource::WindowsResource::new();
    r.set_icon("../../packaging/icon.ico")
        .set("ProductName", "Alpona")
        .set("FileDescription", "Alpona");
    r.compile().expect("add the Windows resources");
}
