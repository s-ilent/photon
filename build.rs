//! Build script: embeds the Windows icon resource into the executable.
//!
//! The window/taskbar icon is set at runtime from `assets/icon-256.png` in
//! `main.rs`; this only covers what Windows reads from the file itself —
//! Explorer, shortcuts and the taskbar's pinned entry. The `.ico` is generated
//! from `assets/icon.png` and committed, so the build needs no image tooling.

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");

    // Build scripts run on the host, so cross-compiling to Windows from a
    // non-Windows machine skips this (the binary then keeps the default icon).
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        // Without these the Properties dialog shows the lowercase package name.
        res.set("FileDescription", "Photon");
        res.set("ProductName", "Photon");
        res.compile()
            .expect("failed to embed the Windows icon resource");
    }
}
