use std::net::SocketAddr;

use reqwest::Client;
use tokio::net::TcpListener;

use throttle::config::Config;

const MAX_TOKENS: u64 = 5;
const REFILL_RATE: u64 = 2;

fn test_config() -> Config {
    Config {
        redis_url: "redis://127.0.0.1:6379".to_string(),
        host: "127.0.0.1".to_string(),
        port: 0,
        bucket_max_tokens: MAX_TOKENS,
        bucket_refill_rate: REFILL_RATE,
    }
}

async fn spawn_server() -> String {
    let config = test_config();
    let (app, _) = throttle::build_app(config)
        .await
        .expect("failed to build app");

    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("failed to bind");
    let addr = listener.local_addr().expect("failed to get local addr");

    tokio::spawn(async move {
        axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .expect("server crashed");
    });

    format!("http://{addr}")
}

/// Flush all rate-limit keys so tests don't interfere with each other.
async fn flush_redis() {
    let client = redis::Client::open("redis://127.0.0.1:6379").expect("redis client");
    let mut conn = client
        .get_multiplexed_async_connection()
        .await
        .expect("redis conn");
    let _: () = redis::cmd("FLUSHDB")
        .query_async(&mut conn)
        .await
        .expect("flushdb");
}

#[tokio::test]
async fn test_allows_requests_within_limit() {
    flush_redis().await;
    let base = spawn_server().await;
    let client = Client::new();

    for i in 0..MAX_TOKENS {
        let res = client
            .get(format!("{base}/api/resource"))
            .send()
            .await
            .expect("request failed");
        assert_eq!(res.status().as_u16(), 200, "request {i} should be allowed");
    }
}

#[tokio::test]
async fn test_denies_requests_over_limit() {
    flush_redis().await;
    let base = spawn_server().await;
    let client = Client::new();

    // Drain the bucket
    for _ in 0..MAX_TOKENS {
        client
            .get(format!("{base}/api/resource"))
            .send()
            .await
            .expect("request failed");
    }

    // This one should be denied
    let res = client
        .get(format!("{base}/api/resource"))
        .send()
        .await
        .expect("request failed");
    assert_eq!(res.status().as_u16(), 429);

    let body: serde_json::Value = res.json().await.expect("json parse");
    assert_eq!(body["error"], "rate_limit_exceeded");
}

#[tokio::test]
async fn test_tokens_refill_over_time() {
    flush_redis().await;
    let base = spawn_server().await;
    let client = Client::new();

    // Drain the bucket
    for _ in 0..MAX_TOKENS {
        client
            .get(format!("{base}/api/resource"))
            .send()
            .await
            .expect("request failed");
    }

    // Confirm we're denied
    let res = client
        .get(format!("{base}/api/resource"))
        .send()
        .await
        .expect("request failed");
    assert_eq!(res.status().as_u16(), 429);

    // Wait for at least one token to refill
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;

    let res = client
        .get(format!("{base}/api/resource"))
        .send()
        .await
        .expect("request failed");
    assert_eq!(res.status().as_u16(), 200, "should succeed after refill");
}

#[tokio::test]
async fn test_rate_limit_headers_present() {
    flush_redis().await;
    let base = spawn_server().await;
    let client = Client::new();

    let res = client
        .get(format!("{base}/api/resource"))
        .send()
        .await
        .expect("request failed");

    assert!(res.headers().contains_key("x-ratelimit-limit"));
    assert!(res.headers().contains_key("x-ratelimit-remaining"));
    assert!(res.headers().contains_key("x-ratelimit-reset"));
}

#[tokio::test]
async fn test_retry_after_header_on_429() {
    flush_redis().await;
    let base = spawn_server().await;
    let client = Client::new();

    for _ in 0..MAX_TOKENS {
        client
            .get(format!("{base}/api/resource"))
            .send()
            .await
            .expect("request failed");
    }

    let res = client
        .get(format!("{base}/api/resource"))
        .send()
        .await
        .expect("request failed");
    assert_eq!(res.status().as_u16(), 429);
    assert!(res.headers().contains_key("retry-after"));
}

#[tokio::test]
async fn test_separate_buckets_per_client() {
    flush_redis().await;
    let base = spawn_server().await;
    let client = Client::new();

    // Drain bucket for client "1.1.1.1"
    for _ in 0..MAX_TOKENS {
        client
            .get(format!("{base}/api/resource"))
            .header("X-Forwarded-For", "1.1.1.1")
            .send()
            .await
            .expect("request failed");
    }

    // Client "1.1.1.1" should be denied
    let res = client
        .get(format!("{base}/api/resource"))
        .header("X-Forwarded-For", "1.1.1.1")
        .send()
        .await
        .expect("request failed");
    assert_eq!(res.status().as_u16(), 429);

    // Client "2.2.2.2" should still have a full bucket
    let res = client
        .get(format!("{base}/api/resource"))
        .header("X-Forwarded-For", "2.2.2.2")
        .send()
        .await
        .expect("request failed");
    assert_eq!(res.status().as_u16(), 200);
}
