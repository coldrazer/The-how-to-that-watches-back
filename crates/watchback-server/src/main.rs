#![forbid(unsafe_code)]

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use watchback_db::quota::Limits;
use watchback_db::WatchbackDb;
use watchback_server::blob::{BlobStore, LocalBlobStore, VercelBlobStore};
use watchback_server::gemini::client::GeminiHttpClient;
use watchback_server::{build_router, AppState, FeatureFlags};

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt::init();

    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(8080);
    let db_path = std::env::var("RUSTYDB_PATH").unwrap_or_else(|_| "./data/watchback.db".into());
    let db = Arc::new(
        WatchbackDb::open_or_create(&db_path)
            .unwrap_or_else(|e| panic!("failed to open RustyDB at {db_path}: {e}")),
    );
    let ip_hash_salt = std::env::var("IP_HASH_SALT").unwrap_or_else(|_| "dev-salt".into());

    let blob: Arc<dyn BlobStore> = match std::env::var("BLOB_READ_WRITE_TOKEN")
        .ok()
        .filter(|v| !v.trim().is_empty())
    {
        Some(token) => Arc::new(VercelBlobStore::new(token)),
        None => Arc::new(LocalBlobStore::new(
            PathBuf::from("./data/blobs"),
            "/api/blobs",
        )),
    };

    let state = AppState::new(
        db,
        FeatureFlags::from_env(),
        Limits::from_env(),
        ip_hash_salt,
        Arc::new(GeminiHttpClient::from_env()),
        blob,
    );
    let app = build_router(state);
    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    tracing::info!("watchback-server listening on {addr} (RustyDB: {db_path})");

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("bind TCP listener");
    axum::serve(listener, app).await.expect("serve HTTP");
}
