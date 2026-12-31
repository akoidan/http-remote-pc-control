use aide::axum::ApiRouter;
use aide::axum::routing::post_with;
use axum::extract::State;
use axum::http::StatusCode;

use crate::Services;
use crate::error::ApiError;
use crate::keyboard::dto::{KeyPressRequest, SetKeyboardLayoutRequest, TypeTextRequest};
use crate::keyboard::service::KeyboardService;
use crate::valid::Valid;

pub fn routes() -> ApiRouter<Services> {
    ApiRouter::new()
        .api_route(
            "/keyboard/key-press",
            post_with(key_press, |o| {
                o.id("KeyboardController_keyPress").tag("Keyboard").summary("Press one or more keys")
            }),
        )
        .api_route(
            "/keyboard/type-text",
            post_with(type_text, |o| o.id("KeyboardController_typeText").tag("Keyboard").summary("Type text")),
        )
        .api_route(
            "/keyboard/set-layout",
            post_with(set_layout, |o| {
                o.id("KeyboardController_setLayout").tag("Keyboard").summary("Change keyboard layout")
            }),
        )
}

async fn key_press(
    State(keyboard): State<KeyboardService>,
    Valid(body): Valid<KeyPressRequest>,
) -> Result<StatusCode, ApiError> {
    keyboard.key_press(body).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn type_text(
    State(keyboard): State<KeyboardService>,
    Valid(body): Valid<TypeTextRequest>,
) -> Result<StatusCode, ApiError> {
    keyboard.type_text(body).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn set_layout(
    State(keyboard): State<KeyboardService>,
    Valid(body): Valid<SetKeyboardLayoutRequest>,
) -> Result<StatusCode, ApiError> {
    keyboard.set_layout(body).await?;
    Ok(StatusCode::NO_CONTENT)
}
