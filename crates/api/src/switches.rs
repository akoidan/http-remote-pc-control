use std::time::Duration;

use aide::axum::ApiRouter;
use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::middleware::{Next, from_fn_with_state};
use axum::response::Response;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};

use crate::error::ApiError;

const LONGEST_SKIP: Duration = Duration::from_secs(5);

/// Parts of the API that can be turned off for everybody.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Switches {
    pub keyboard: bool,
    pub mouse: bool,
    pub windows: bool,
    pub processes: bool,
    pub files: bool,
    pub clipboard: bool,
    pub screenshots: bool,
}

impl Default for Switches {
    fn default() -> Self {
        Self {
            keyboard: true,
            mouse: true,
            windows: true,
            processes: true,
            files: true,
            clipboard: true,
            screenshots: true,
        }
    }
}

/// The endpoints stay, but refuse every request.
pub fn switched<S: Clone + Send + Sync + 'static>(name: &'static str, on: bool, routes: ApiRouter<S>) -> ApiRouter<S> {
    if on { routes } else { routes.route_layer(from_fn_with_state(name, refuse)) }
}

async fn refuse(State(name): State<&'static str>, request: Request, _: Next) -> Result<Response, ApiError> {
    // otherwise the connection closes while the client still sends a file, and it may never see the answer
    let mut rest = request.into_body().into_data_stream();
    tokio::spawn(tokio::time::timeout(LONGEST_SKIP, async move { while let Some(Ok(_)) = rest.next().await {} }));
    Err(ApiError::new(StatusCode::FORBIDDEN, format!("\"{name}\" is turned off in config.json of this PC")))
}
