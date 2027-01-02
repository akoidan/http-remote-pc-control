use aide::axum::ApiRouter;
use aide::axum::routing::{get_with, post_with};
use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;

use crate::Services;
use crate::error::ApiError;
use crate::mouse::dto::{MouseClickRequest, MouseMoveHumanRequest, MousePositionRR, MouseScrollRequest};
use crate::mouse::service::MouseService;
use crate::valid::Valid;

pub fn routes() -> ApiRouter<Services> {
    ApiRouter::new()
        .api_route(
            "/mouse/position",
            get_with(get_position, |o| {
                o.id("MouseController_getPosition")
                    .tag("Mouse")
                    .summary("Returns X,Y of current mouse position, absolute to all monitors")
            }),
        )
        .api_route(
            "/mouse/move-left-click",
            post_with(move_left_click, |o| {
                o.id("MouseController_moveLeftClick")
                    .tag("Mouse")
                    .summary("Instantly moves mouse to the position and performs a left click there")
            }),
        )
        .api_route(
            "/mouse/move",
            post_with(set_mouse_position, |o| {
                o.id("MouseController_setMousePosition")
                    .tag("Mouse")
                    .summary("Mouse move to the point, absolute coordinate for all monitors")
            }),
        )
        .api_route(
            "/mouse/move-human",
            post_with(mouse_move_human, |o| {
                o.id("MouseController_mouseMoveHuman").tag("Mouse").summary("Moves mouse in a human pattern with time")
            }),
        )
        .api_route(
            "/mouse/click",
            post_with(click, |o| {
                o.id("MouseController_click").tag("Mouse").summary("Click mouse on the current position")
            }),
        )
        .api_route(
            "/mouse/scroll",
            post_with(scroll, |o| {
                o.id("MouseController_scroll").tag("Mouse").summary("Turns the mouse wheel on the current position")
            }),
        )
}

async fn get_position(State(mouse): State<MouseService>) -> Result<Json<MousePositionRR>, ApiError> {
    mouse.get_position().await.map(Json)
}

async fn move_left_click(
    State(mouse): State<MouseService>,
    Valid(event): Valid<MousePositionRR>,
) -> Result<StatusCode, ApiError> {
    mouse.move_left_click(event).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn set_mouse_position(
    State(mouse): State<MouseService>,
    Valid(event): Valid<MousePositionRR>,
) -> Result<StatusCode, ApiError> {
    mouse.set_mouse_position(event).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn mouse_move_human(
    State(mouse): State<MouseService>,
    Valid(event): Valid<MouseMoveHumanRequest>,
) -> Result<StatusCode, ApiError> {
    mouse.mouse_move_human(event).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn click(
    State(mouse): State<MouseService>,
    Valid(event): Valid<MouseClickRequest>,
) -> Result<StatusCode, ApiError> {
    mouse.click(event).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn scroll(
    State(mouse): State<MouseService>,
    Valid(body): Valid<MouseScrollRequest>,
) -> Result<StatusCode, ApiError> {
    mouse.scroll(body).await?;
    Ok(StatusCode::NO_CONTENT)
}
