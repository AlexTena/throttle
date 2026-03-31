pub mod config;
pub mod limiter;
pub mod middleware;
pub mod store;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Instant;

use axum::{Json, Router, extract::State, middleware::from_fn_with_state, routing::get};
use serde_json::{Value, json};
use tower_http::trace::TraceLayer;

use crate::config::Config;
use crate::limiter::TokenBucketConfig;
use crate::middleware::rate_limit_middleware;
use crate::store::RedisStore;

#[derive(Clone)]
pub struct AppState {
    pub store: RedisStore,
    pub config: Config,
    pub started_at: Arc<Instant>,
}

/// Build the full router, ready to serve.
pub async fn build_app(config: Config) -> anyhow::Result<(Router, SocketAddr)> {
    let bucket_config = TokenBucketConfig {
        max_tokens: config.bucket_max_tokens,
        refill_rate: config.bucket_refill_rate,
    };
    let store = RedisStore::new(&config.redis_url, bucket_config).await?;

    let state = AppState {
        store: store.clone(),
        config,
        started_at: Arc::new(Instant::now()),
    };

    let app = Router::new()
        .route("/api/resource", get(resource))
        .layer(from_fn_with_state(store, rate_limit_middleware))
        .route("/", get(health))
        .route("/api/status", get(status))
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    Ok((app, SocketAddr::from(([127, 0, 0, 1], 0))))
}

async fn health() -> Json<Value> {
    Json(json!({"status": "ok"}))
}

async fn resource() -> Json<Value> {
    Json(json!({"data": "protected resource"}))
}

async fn status(State(state): State<AppState>) -> Json<Value> {
    let redis_ok = state.store.ping().await.is_ok();
    let uptime_secs = state.started_at.elapsed().as_secs();

    Json(json!({
        "max_tokens": state.config.bucket_max_tokens,
        "refill_rate": state.config.bucket_refill_rate,
        "redis_connected": redis_ok,
        "uptime_seconds": uptime_secs,
    }))
}
