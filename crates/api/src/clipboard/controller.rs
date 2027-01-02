use aide::axum::ApiRouter;
use aide::axum::routing::get_with;
use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;

use crate::Services;
use crate::clipboard::dto::ClipboardText;
use crate::clipboard::service::ClipboardService;
use crate::error::ApiError;
use crate::valid::Valid;

pub fn routes() -> ApiRouter<Services> {
    ApiRouter::new().api_route(
        "/clipboard",
        get_with(get_clipboard, |o| {
            o.id("ClipboardController_getClipboard").tag("Clipboard").summary("Returns the copied text")
        })
        .put_with(set_clipboard, |o| {
            o.id("ClipboardController_setClipboard").tag("Clipboard").summary("Copies a text, up to 2 MB")
        }),
    )
}

async fn get_clipboard(State(clipboard): State<ClipboardService>) -> Result<Json<ClipboardText>, ApiError> {
    clipboard.get().await.map(Json)
}

async fn set_clipboard(
    State(clipboard): State<ClipboardService>,
    Valid(body): Valid<ClipboardText>,
) -> Result<StatusCode, ApiError> {
    clipboard.set(body).await?;
    Ok(StatusCode::NO_CONTENT)
}
