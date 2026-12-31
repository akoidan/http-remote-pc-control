//! Prints what the read-only calls return: `cargo run -p native --example look -- <pid or a part of the name>`

use native::create;

fn main() -> anyhow::Result<()> {
    let native = create()?;
    println!("mouse {:?}", native.get_mouse_position()?);
    let monitors = native.get_monitors();
    println!("monitors {monitors:?}");
    for mid in monitors.unwrap_or_default() {
        println!("{mid} {:?}", native.get_monitor_info(mid)?);
    }
    println!("active window {:?}", native.get_window_info(native.get_window_active_id()?)?);
    for text in std::env::args().skip(1) {
        let Ok(pid) = text.parse() else {
            println!("{text}: {:?}", native::find_pid_by_name(&text)?);
            continue;
        };
        println!("{:?}", native.get_process_info(pid)?);
        for wid in native.get_windows_by_process_id(pid)? {
            println!("{:?}", native.get_window_info(wid)?);
        }
    }
    Ok(())
}
