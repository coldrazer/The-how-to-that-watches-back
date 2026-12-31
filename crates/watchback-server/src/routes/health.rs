use axum::extract::State;
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Serialize;

use crate::AppState;

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct HealthResponse {
    pub live: bool,
    pub duplex: bool,
    pub teach: bool,
}

pub async fn health(State(state): State<AppState>) -> Response {
    let body = HealthResponse {
        live: state.flags.live,
        duplex: state.flags.duplex,
        teach: state.flags.teach,
    };
    let mut res = (StatusCode::OK, Json(body)).into_response();
    res.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    );
    res
}
