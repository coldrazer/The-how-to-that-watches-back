use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::Value;
use tower::ServiceExt;
use watchback_server::{build_router, AppState, FeatureFlags};

#[tokio::test]
async fn health_returns_false_flags_by_default() {
    let app = build_router(AppState {
        flags: FeatureFlags::default(),
    });
    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers().get("cache-control").unwrap(),
        "no-store"
    );
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let json: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        json,
        serde_json::json!({ "live": false, "duplex": false, "teach": false })
    );
}

#[tokio::test]
async fn health_reflects_enabled_flags() {
    let app = build_router(AppState {
        flags: FeatureFlags {
            live: true,
            duplex: false,
            teach: true,
        },
    });
    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let json: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        json,
        serde_json::json!({ "live": true, "duplex": false, "teach": true })
    );
}
