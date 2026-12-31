use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use tracing::{error, warn};
use x11rb::atom_manager;
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{Screen, Window};
use x11rb::rust_connection::RustConnection;

use crate::NativeModule;

atom_manager! {
    pub Atoms: AtomsCookie {
        _NET_ACTIVE_WINDOW,
        _NET_CLIENT_LIST,
        _NET_WM_NAME,
        _NET_WM_PID,
        _NET_WM_STATE,
        _NET_WM_STATE_HIDDEN,
        _NET_WM_STATE_MAXIMIZED_HORZ,
        _NET_WM_STATE_MAXIMIZED_VERT,
        _NET_WM_WINDOW_OPACITY,
        _XKB_RULES_NAMES,
    }
}

/// One connection to the X server for everything.
pub struct Linux {
    pub connection: Arc<RustConnection>,
    pub atoms: Atoms,
    screen: usize,
}

pub fn create() -> Result<Box<dyn NativeModule>> {
    let (connection, screen) = x11rb::connect(None).context("Couldn't open main display")?;
    let atoms = Atoms::new(&connection)?.reply()?;
    let connection = Arc::new(connection);
    std::thread::Builder::new().name("x11".to_owned()).spawn({
        let connection = connection.clone();
        move || exit_when_disconnected(&connection)
    })?;
    Ok(Box::new(Linux { connection, atoms, screen }))
}

/// Nothing works without the X server, and there's no way to reconnect. systemd starts the app again.
fn exit_when_disconnected(connection: &RustConnection) {
    loop {
        match connection.wait_for_event() {
            Ok(Event::Error(e)) => warn!("X server refused a request: {e:?}"),
            Ok(_) => {}
            Err(e) => {
                error!("Lost connection to the X server: {e}");
                // the log is printed from another thread
                std::thread::sleep(Duration::from_secs(1));
                std::process::exit(1);
            }
        }
    }
}

impl Linux {
    pub fn screen(&self) -> &Screen {
        &self.connection.setup().roots[self.screen]
    }

    pub fn root(&self) -> Window {
        self.screen().root
    }
}
