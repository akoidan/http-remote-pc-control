use crate::NativeThread;
use crate::error::ApiError;
use crate::run::run;
use crate::window::dto::{SetWindowPropertiesRequest, WindowResponse};

#[derive(Clone)]
pub struct WindowService {
    native: NativeThread,
}

impl WindowService {
    pub fn new(native: NativeThread) -> Self {
        Self { native }
    }

    pub async fn get_active_window_info(&self) -> Result<WindowResponse, ApiError> {
        let work = self.native.run(|native| {
            let wid = native.get_window_active_id()?;
            Ok(native.get_window_info(wid)?.into())
        });
        run("getActiveWindowInfo", [(); 0], work).await
    }

    pub async fn set_window_active(&self, wid: i64) -> Result<(), ApiError> {
        run("setWindowActive", [wid], self.native.run(move |native| native.set_window_active(wid))).await
    }

    pub async fn get_window_info(&self, wid: i64) -> Result<WindowResponse, ApiError> {
        let work = self.native.run(move |native| Ok(native.get_window_info(wid)?.into()));
        run("getWindowInfo", [wid], work).await
    }

    pub async fn set_window_properties(&self, wid: i64, body: SetWindowPropertiesRequest) -> Result<(), ApiError> {
        let SetWindowPropertiesRequest { bounds, state, opacity } = body;
        let work = self.native.run(move |native| {
            if let Some(opacity) = opacity {
                native.set_window_opacity(wid, opacity)?;
            }
            if let Some(bounds) = bounds {
                native.set_window_bounds(wid, bounds.into())?;
            }
            if let Some(state) = state {
                native.set_window_state(wid, state.into())?;
            }
            Ok(())
        });
        run("setWindowProperties", (wid, &body), work).await
    }
}
