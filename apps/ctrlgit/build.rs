//! Embeds the icon and version information in `ctrlgit.exe`, so Explorer, the taskbar, the
//! Start menu shortcut and the installer show the CtrlGit icon. Nothing to do for other targets.

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon("assets/icon.ico")
        .set("ProductName", "CtrlGit")
        .set("FileDescription", "CtrlGit")
        .set("LegalCopyright", "Matteo Dal Molin, MIT License");
    if let Err(error) = resource.compile() {
        panic!("could not embed the Windows resources: {error}");
    }
}
