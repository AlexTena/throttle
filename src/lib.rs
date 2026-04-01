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

use crate::config::{Algorithm, Config};
use crate::limiter::{SlidingWindowConfig, TokenBucketConfig};
use crate::middleware::rate_limit_middleware;
use crate::store::{RateLimiter, RedisStore};

#[derive(Clone)]
pub struct AppState {
    pub store: RedisStore,
    pub config: Config,
    pub started_at: Arc<Instant>,
}

/// Build the full router, ready to serve.
pub async fn build_app(config: Config) -> anyhow::Result<(Router, SocketAddr)> {
    let limiter = match config.algorithm {
        Algorithm::TokenBucket => RateLimiter::TokenBucket(TokenBucketConfig {
            max_tokens: config.bucket_max_tokens,
            refill_rate: config.bucket_refill_rate,
        }),
        Algorithm::SlidingWindow => RateLimiter::SlidingWindow(SlidingWindowConfig {
            max_requests: config.bucket_max_tokens,
            window_size_ms: config.window_size_secs * 1000,
        }),
    };
    let store = RedisStore::new(&config.redis_url, limiter).await?;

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
        "algorithm": state.config.algorithm,
        "max_tokens": state.config.bucket_max_tokens,
        "refill_rate": state.config.bucket_refill_rate,
        "window_size_secs": state.config.window_size_secs,
        "redis_connected": redis_ok,
        "uptime_seconds": uptime_secs,
    }))
}
