use aide::axum::ApiRouter;
use aide::axum::routing::post_with;
use axum::extract::State;
use axum::{Extension, Json};

use crate::Services;
use crate::connect::dto::{AcceptRequest, AcceptResponse, ConnectRequest, ConnectResponse, PasswordMessage};
use crate::connect::service::ConnectService;
use crate::error::ApiError;
use crate::peer::Peer;
use crate::valid::Valid;

/// The only endpoints that answer unknown PCs.
pub fn routes() -> ApiRouter<Services> {
    ApiRouter::new()
        .api_route(
            "/connect",
            post_with(connect, |o| {
                o.id("ConnectController_connect").tag("Connect").summary("Asks to pair with this PC")
            }),
        )
        .api_route(
            "/connect/password",
            post_with(password, |o| {
                o.id("ConnectController_password")
                    .tag("Connect")
                    .summary("Exchanges messages to check the one-time password without sending it")
            }),
        )
        .api_route(
            "/connect/accept",
            post_with(accept, |o| {
                o.id("ConnectController_accept").tag("Connect").summary(
                    "Waits until the user of this PC accepts, up to a minute. Then the client can use all endpoints",
                )
            }),
        )
}

async fn connect(
    State(connect): State<ConnectService>,
    Extension(peer): Extension<Peer>,
    Valid(body): Valid<ConnectRequest>,
) -> Result<Json<ConnectResponse>, ApiError> {
    connect.connect(&peer, body).map(Json)
}

async fn password(
    State(connect): State<ConnectService>,
    Extension(peer): Extension<Peer>,
    Valid(body): Valid<PasswordMessage>,
) -> Result<Json<PasswordMessage>, ApiError> {
    connect.password(&peer, body).map(Json)
}

async fn accept(
    State(connect): State<ConnectService>,
    Extension(peer): Extension<Peer>,
    Valid(body): Valid<AcceptRequest>,
) -> Result<Json<AcceptResponse>, ApiError> {
    connect.accept(&peer, body).await.map(Json)
}
