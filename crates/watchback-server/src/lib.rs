#![forbid(unsafe_code)]

pub mod routes;

use axum::Router;

#[derive(Clone, Debug, Default)]
pub struct FeatureFlags {
    pub live: bool,
    pub duplex: bool,
    pub teach: bool,
}

impl FeatureFlags {
    pub fn from_env() -> Self {
        Self {
            live: std::env::var("LIVE_ENABLED").ok().as_deref() == Some("true"),
            duplex: std::env::var("DUPLEX_ENABLED").ok().as_deref() == Some("true"),
            teach: std::env::var("TEACH_ENABLED").ok().as_deref() == Some("true"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct AppState {
    pub flags: FeatureFlags,
}

pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/api/health", axum::routing::get(routes::health::health))
        .with_state(state)
}
