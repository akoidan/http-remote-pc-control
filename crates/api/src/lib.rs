//! The HTTP API.

mod app;
mod connect;
mod error;
mod file;
mod keyboard;
mod monitor;
mod mouse;
mod native_thread;
mod one_of;
mod openapi;
mod peer;
mod process;
mod request;
mod run;
mod valid;
mod window;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use aide::axum::ApiRouter;
use axum::Router;
use axum::extract::FromRef;
use axum::middleware::from_fn_with_state;

pub use connect::service::{ConnectService, Decision, PairingSettings, PairingUi, Question};
pub use native_thread::NativeThread;
pub use openapi::openapi;
pub use peer::Peer;
pub use process::dto::LaunchExeRequest;
pub use process::execute_service::{ExecuteService, OsExecuteService};
pub use request::{request_id, with_request_id};

use crate::file::service::FileService;
use crate::keyboard::service::KeyboardService;
use crate::monitor::service::MonitorService;
use crate::mouse::service::MouseService;
use crate::process::service::ProcessService;
use crate::window::service::WindowService;

/// 0..1, tests use a fixed value.
pub type Random = fn() -> f64;

#[derive(Clone, FromRef)]
pub(crate) struct Services {
    keyboard: KeyboardService,
    mouse: MouseService,
    window: WindowService,
    monitor: MonitorService,
    process: ProcessService,
    file: FileService,
    connect: ConnectService,
}

/// Every request needs a [`Peer`] in its extensions, otherwise it's refused.
pub fn router(
    native: NativeThread,
    execute: Arc<dyn ExecuteService>,
    random: Random,
    connect: ConnectService,
) -> Router {
    let services = Services {
        keyboard: KeyboardService::new(native.clone(), random),
        mouse: MouseService::new(native.clone(), random),
        window: WindowService::new(native.clone()),
        monitor: MonitorService::new(native.clone()),
        process: ProcessService::new(native, execute),
        file: FileService::new(downloads()),
        connect: connect.clone(),
    };
    let open: Router<Services> = connect::controller::routes().into();
    let protected: Router<Services> = protected_routes().into();
    // not on single endpoints, so a new one can't be forgotten
    let protected = protected.route_layer(from_fn_with_state(connect, peer::only_known_keys));
    request::with_logs(open.merge(protected).with_state(services))
}

/// People can move it, e.g. to another disk.
fn downloads() -> Option<PathBuf> {
    dirs::download_dir().or_else(|| Some(dirs::home_dir()?.join("Downloads")))
}

/// For the documentation.
fn routes() -> ApiRouter<Services> {
    connect::controller::routes().merge(protected_routes())
}

/// Only for paired PCs.
fn protected_routes() -> ApiRouter<Services> {
    ApiRouter::new()
        .merge(app::controller::routes())
        .merge(keyboard::controller::routes())
        .merge(mouse::controller::routes())
        .merge(window::controller::routes())
        .merge(monitor::controller::routes())
        .merge(process::controller::routes())
        .merge(file::controller::routes())
}

async fn sleep(ms: f64) {
    // not longer than a day, larger numbers don't fit
    tokio::time::sleep(Duration::from_secs_f64(ms.clamp(0.0, 86_400_000.0) / 1000.0)).await;
}
