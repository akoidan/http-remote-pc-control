//! Puts the icon into the app.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    // icon and version in Explorer and in the taskbar
    #[cfg(windows)]
    {
        println!("cargo::rerun-if-changed=../../assets/http-remote-pc-control.ico");
        winresource::WindowsResource::new()
            .set_icon("../../assets/http-remote-pc-control.ico")
            .compile()
            .expect("icon");
    }
}
