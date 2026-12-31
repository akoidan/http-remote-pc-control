use aide::axum::ApiRouter;
use aide::axum::routing::{get_with, post_with};
use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;

use crate::Services;
use crate::error::ApiError;
use crate::valid::{PathId, Valid};
use crate::window::dto::{SetWindowPropertiesRequest, WindowId, WindowResponse};
use crate::window::service::WindowService;

pub fn routes() -> ApiRouter<Services> {
    ApiRouter::new()
        .api_route(
            "/window/by-wid/{wid}",
            get_with(get_window_info, |o| {
                o.id("WindowController_getWindowInfo")
                    .tag("Window")
                    .summary("Gets window information about specified window")
            })
            .patch_with(set_window_properties, |o| {
                o.id("WindowController_setWindowProperties").tag("Window").summary("Set window properties")
            }),
        )
        .api_route(
            "/window/active",
            get_with(get_active_window_info, |o| {
                o.id("WindowController_getActiveWindowInfo")
                    .tag("Window")
                    .summary("Gets information about active window")
            }),
        )
        .api_route(
            "/window/by-wid/{wid}/focus",
            post_with(set_window_active, |o| {
                o.id("WindowController_setWindowActive")
                    .tag("Window")
                    .summary("Focuses (brings to foreground) a window by its id")
            }),
        )
}

async fn get_window_info(
    State(window): State<WindowService>,
    PathId(WindowId { wid }): PathId<WindowId>,
) -> Result<Json<WindowResponse>, ApiError> {
    window.get_window_info(wid).await.map(Json)
}

async fn get_active_window_info(State(window): State<WindowService>) -> Result<Json<WindowResponse>, ApiError> {
    window.get_active_window_info().await.map(Json)
}

async fn set_window_properties(
    State(window): State<WindowService>,
    PathId(WindowId { wid }): PathId<WindowId>,
    Valid(body): Valid<SetWindowPropertiesRequest>,
) -> Result<StatusCode, ApiError> {
    window.set_window_properties(wid, body).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn set_window_active(
    State(window): State<WindowService>,
    PathId(WindowId { wid }): PathId<WindowId>,
) -> Result<StatusCode, ApiError> {
    window.set_window_active(wid).await?;
    Ok(StatusCode::NO_CONTENT)
}
