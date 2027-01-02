use aide::OperationOutput;
use aide::axum::ApiRouter;
use aide::axum::routing::get_with;
use aide::generate::GenContext;
use aide::openapi::{Operation, Response as Documented};
use axum::extract::State;
use axum::http::header::CONTENT_TYPE;
use axum::response::{IntoResponse, Response};

use crate::Services;
use crate::error::ApiError;
use crate::openapi::file_response;
use crate::screen::dto::ScreenshotQuery;
use crate::screen::service::ScreenService;
use crate::valid::ValidQuery;

const PNG: &str = "image/png";

pub fn routes() -> ApiRouter<Services> {
    ApiRouter::new().api_route(
        "/screenshot",
        get_with(take_screenshot, |o| {
            o.id("ScreenController_takeScreenshot").tag("Screen").summary(
                "Image of a monitor or a window. One pixel is one pixel of a mouse position, also on Retina displays. \
                 On Linux a window is captured with everything that covers it, on other systems without",
            )
        }),
    )
}

async fn take_screenshot(
    State(screen): State<ScreenService>,
    ValidQuery(query): ValidQuery<ScreenshotQuery>,
) -> Result<Png, ApiError> {
    screen.take_screenshot(query).await.map(Png)
}

struct Png(Vec<u8>);

impl IntoResponse for Png {
    fn into_response(self) -> Response {
        ([(CONTENT_TYPE, PNG)], self.0).into_response()
    }
}

impl OperationOutput for Png {
    type Inner = Self;

    fn inferred_responses(_: &mut GenContext, _: &mut Operation) -> Vec<(Option<u16>, Documented)> {
        vec![(Some(200), file_response(&[PNG]))]
    }
}
