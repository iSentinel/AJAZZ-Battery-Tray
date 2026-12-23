//! Build step: put the program icon and a short description into the
//! Windows program file, so Explorer and the task manager show them.
//! On other systems this step does nothing.

fn main() {
    println!("cargo:rerun-if-changed=assets/ajazz-tray.ico");
    // The system the program is built FOR (not the one doing the build).
    let target = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target != "windows" {
        return;
    }
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon("assets/ajazz-tray.ico");
    resource.set("ProductName", "AJAZZ Battery Tray (Rust experiment)");
    resource.set("FileDescription", "AJAZZ Battery Tray (Rust experiment)");
    // Stop the build when the icon cannot be added, so a program file
    // without its icon is never produced by accident.
    if let Err(error) = resource.compile() {
        panic!("the program icon could not be added: {error}");
    }
}
