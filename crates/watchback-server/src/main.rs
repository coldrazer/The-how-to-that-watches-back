#![forbid(unsafe_code)]

use std::net::SocketAddr;
use watchback_server::{build_router, AppState, FeatureFlags};

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt::init();

    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(8080);

    let state = AppState {
        flags: FeatureFlags::from_env(),
    };
    let app = build_router(state);
    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    tracing::info!("watchback-server listening on {addr}");

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("bind TCP listener");
    axum::serve(listener, app).await.expect("serve HTTP");
}
