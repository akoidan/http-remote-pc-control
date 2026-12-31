use aide::axum::ApiRouter;
use aide::axum::routing::get_with;
use axum::Json;

use crate::Services;
use crate::app::dto::{PingResponse, Status};

pub fn routes() -> ApiRouter<Services> {
    ApiRouter::new().api_route(
        "/app/ping",
        get_with(ping, |o| {
            o.id("AppController_ping").tag("App").summary("Pings this client to test whether it's working")
        }),
    )
}

async fn ping() -> Json<PingResponse> {
    Json(PingResponse { status: Status::Ok, version: env!("CARGO_PKG_VERSION").to_owned() })
}
