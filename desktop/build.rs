//! Puts the logo on ghosting.exe.
fn main() {
    println!("cargo:rerun-if-changed=../assets/logo/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new().set_icon("../assets/logo/icon.ico").set("ProductName", "Ghosting").set("FileDescription", "Ghosting").compile().expect("icon");
    }
}
