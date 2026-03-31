use std::net::SocketAddr;

use axum::{
    Json,
    body::Body,
    extract::{ConnectInfo, State},
    http::{HeaderMap, Request, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
};
use serde_json::json;

use crate::store::RedisStore;

pub async fn rate_limit_middleware(
    State(store): State<RedisStore>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    request: Request<Body>,
    next: Next,
) -> Response {
    let client_ip = extract_client_ip(&headers, &addr);

    match store.check_rate_limit(&client_ip).await {
        Ok(result) if result.allowed => {
            tracing::info!(client_ip = %client_ip, remaining = result.remaining, "Request allowed");
            let mut response = next.run(request).await;
            inject_rate_limit_headers(response.headers_mut(), &result);
            response
        }
        Ok(result) => {
            tracing::warn!(client_ip = %client_ip, retry_after = result.retry_after, "Rate limited");
            let mut response = (
                StatusCode::TOO_MANY_REQUESTS,
                Json(json!({
                    "error": "rate_limit_exceeded",
                    "message": "Too many requests. Please try again later.",
                    "retry_after": result.retry_after,
                })),
            )
                .into_response();
            inject_rate_limit_headers(response.headers_mut(), &result);
            response
                .headers_mut()
                .insert("Retry-After", result.retry_after.into());
            response
        }
        // Fail open: if Redis is down, let the request through
        Err(e) => {
            tracing::error!(error = %e, "Redis error, failing open");
            next.run(request).await
        }
    }
}

fn extract_client_ip(headers: &HeaderMap, addr: &SocketAddr) -> String {
    headers
        .get("X-Forwarded-For")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(',').next())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| addr.ip().to_string())
}

fn inject_rate_limit_headers(headers: &mut HeaderMap, result: &crate::limiter::RateLimitResult) {
    headers.insert("X-RateLimit-Limit", result.limit.into());
    headers.insert("X-RateLimit-Remaining", result.remaining.into());
    headers.insert("X-RateLimit-Reset", result.reset_at.into());
}
