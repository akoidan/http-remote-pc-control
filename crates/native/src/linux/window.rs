use anyhow::{Context, Result, ensure};
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ClientMessageEvent, ConfigureWindowAux, ConnectionExt as _, EventMask, GetPropertyReply,
    InputFocus, PropMode, StackMode, Window,
};
use x11rb::wrapper::ConnectionExt as _;

use super::module::Linux;
use super::process::process_path;
use crate::{Bounds, WindowAction, WindowInfo, WindowNative};

const STATE_REMOVE: u32 = 0;
const STATE_ADD: u32 = 1;

impl WindowNative for Linux {
    fn set_window_active(&self, wid: i64) -> Result<()> {
        let window = self.find_window(wid)?;
        // 2 = asked by a pager, window managers don't refuse those
        self.ask_window_manager(window, self.atoms._NET_ACTIVE_WINDOW, [2, x11rb::CURRENT_TIME, 0, 0, 0])?;
        // for window managers that don't support it
        let above = ConfigureWindowAux::new().stack_mode(StackMode::ABOVE);
        self.connection.configure_window(window, &above)?.check()?;
        let focus = self.connection.set_input_focus(InputFocus::POINTER_ROOT, window, x11rb::CURRENT_TIME)?;
        // fails for a minimized window, the window manager is still restoring it
        focus.ignore_error();
        // without it the request could stay in the buffer
        self.connection.sync()?;
        Ok(())
    }

    fn get_window_active_id(&self) -> Result<i64> {
        let reply = self.property(self.root(), self.atoms._NET_ACTIVE_WINDOW, AtomEnum::WINDOW)?;
        let window = reply.value32().and_then(|mut values| values.next());
        Ok(window.context("Failed to get active window: No EWMH support or window manager not compliant")?.into())
    }

    fn get_windows_by_process_id(&self, pid: i64) -> Result<Vec<i64>> {
        let reply = self.property(self.root(), self.atoms._NET_CLIENT_LIST, AtomEnum::WINDOW)?;
        let windows =
            reply.value32().context("Failed to get client list: No EWMH support or window manager not compliant")?;
        // some may have been closed by now
        let own = windows.filter(|window| self.process_of(*window).is_ok_and(|found| found == Some(pid)));
        Ok(own.map(i64::from).collect())
    }

    fn set_window_state(&self, wid: i64, action: WindowAction) -> Result<()> {
        let window = self.find_window(wid)?;
        let atoms = self.atoms;
        let change = |data| self.ask_window_manager(window, atoms._NET_WM_STATE, data);
        match action {
            WindowAction::Show => self.connection.map_window(window)?.check()?,
            WindowAction::Hide => self.connection.unmap_window(window)?.check()?,
            WindowAction::Minimize => change([STATE_ADD, atoms._NET_WM_STATE_HIDDEN, 0, 0, 0])?,
            WindowAction::Restore => {
                change([STATE_REMOVE, atoms._NET_WM_STATE_HIDDEN, 0, 0, 0])?;
                self.connection.map_window(window)?.check()?;
            }
            WindowAction::Maximize => {
                let (vertical, horizontal) = (atoms._NET_WM_STATE_MAXIMIZED_VERT, atoms._NET_WM_STATE_MAXIMIZED_HORZ);
                change([STATE_ADD, vertical, horizontal, 0, 0])?;
            }
        }
        Ok(())
    }

    fn get_window_info(&self, wid: i64) -> Result<WindowInfo> {
        let window = self.find_window(wid)?;
        let pid = self.process_of(window)?;
        let size = self.connection.get_geometry(window)?.reply()?;
        // the window manager puts windows into frames, so their own position isn't the one on the screen
        let position = self.connection.translate_coordinates(window, self.root(), 0, 0)?.reply()?;
        Ok(WindowInfo {
            wid,
            pid,
            path: pid.map(process_path).transpose()?,
            bounds: Bounds {
                x: position.dst_x.into(),
                y: position.dst_y.into(),
                width: size.width.into(),
                height: size.height.into(),
            },
            opacity: self.opacity(window)?,
            title: self.title(window)?,
            parent_wid: self.connection.query_tree(window)?.reply()?.parent.into(),
        })
    }

    fn set_window_bounds(&self, wid: i64, bounds: Bounds) -> Result<()> {
        let window = self.find_window(wid)?;
        let Bounds { x, y, width, height } = bounds;
        ensure!(width > 0 && height > 0, "Invalid window dimensions");
        let values = ConfigureWindowAux::new().x(x).y(y).width(width as u32).height(height as u32);
        Ok(self.connection.configure_window(window, &values)?.check()?)
    }

    fn set_window_opacity(&self, wid: i64, opacity: f64) -> Result<()> {
        let window = self.find_window(wid)?;
        ensure!((0.0..=1.0).contains(&opacity), "Opacity must be between 0 and 1");
        let (name, value) = (self.atoms._NET_WM_WINDOW_OPACITY, (opacity * f64::from(u32::MAX)) as u32);
        let cookie =
            self.connection.change_property32(PropMode::REPLACE, window, name, AtomEnum::CARDINAL, &[value])?;
        Ok(cookie.check()?)
    }
}

impl Linux {
    pub fn find_window(&self, wid: i64) -> Result<Window> {
        const NOT_FOUND: &str = "Window with current id not found";
        let window = u32::try_from(wid).context(NOT_FOUND)?;
        self.connection.get_window_attributes(window)?.reply().context(NOT_FOUND)?;
        Ok(window)
    }

    fn ask_window_manager(&self, window: Window, message: Atom, data: [u32; 5]) -> Result<()> {
        let event = ClientMessageEvent::new(32, window, message, data);
        let mask = EventMask::SUBSTRUCTURE_NOTIFY | EventMask::SUBSTRUCTURE_REDIRECT;
        Ok(self.connection.send_event(false, self.root(), mask, event)?.check()?)
    }

    fn property(&self, window: Window, name: Atom, kind: impl Into<Atom>) -> Result<GetPropertyReply> {
        // up to 256 KB
        Ok(self.connection.get_property(false, window, name, kind, 0, 0x1_0000)?.reply()?)
    }

    /// Not every window has one.
    fn process_of(&self, window: Window) -> Result<Option<i64>> {
        let reply = self.property(window, self.atoms._NET_WM_PID, AtomEnum::CARDINAL)?;
        let pid = reply.value32().and_then(|mut values| values.next());
        Ok(pid.filter(|&pid| pid != 0).map(i64::from))
    }

    fn title(&self, window: Window) -> Result<String> {
        let reply = self.property(window, self.atoms._NET_WM_NAME, AtomEnum::ANY)?;
        if !reply.value.is_empty() {
            return Ok(String::from_utf8_lossy(&reply.value).into_owned());
        }
        let reply = self.property(window, AtomEnum::WM_NAME.into(), AtomEnum::ANY)?;
        if reply.type_ == u32::from(AtomEnum::STRING) {
            // Latin-1
            return Ok(reply.value.iter().map(|&byte| char::from(byte)).collect());
        }
        Ok(String::from_utf8_lossy(&reply.value).into_owned())
    }

    /// 1 unless somebody has set it.
    fn opacity(&self, window: Window) -> Result<f64> {
        let reply = self.property(window, self.atoms._NET_WM_WINDOW_OPACITY, AtomEnum::CARDINAL)?;
        let value = reply.value32().and_then(|mut values| values.next());
        Ok(value.map_or(1.0, |value| f64::from(value) / f64::from(u32::MAX)))
    }
}
