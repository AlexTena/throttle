use redis::Client;
use redis::aio::ConnectionManager;

use crate::limiter::{
    RateLimitResult, SlidingWindowConfig, TokenBucketConfig, now_ms, parse_script_result,
};

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("Redis error: {0}")]
    Redis(#[from] redis::RedisError),
}

#[derive(Clone)]
pub enum RateLimiter {
    TokenBucket(TokenBucketConfig),
    SlidingWindow(SlidingWindowConfig),
}

#[derive(Clone)]
pub struct RedisStore {
    conn: ConnectionManager,
    limiter: RateLimiter,
}

impl RedisStore {
    pub async fn new(redis_url: &str, limiter: RateLimiter) -> Result<Self, StoreError> {
        let client = Client::open(redis_url)?;
        let conn = ConnectionManager::new(client).await?;
        Ok(Self { conn, limiter })
    }

    pub async fn check_rate_limit(&self, client_key: &str) -> Result<RateLimitResult, StoreError> {
        let mut conn = self.conn.clone();
        let now = now_ms();

        let result: Vec<u64> = match &self.limiter {
            RateLimiter::TokenBucket(cfg) => {
                let bucket_key = format!("rl:tb:{client_key}");
                redis::Script::new(crate::limiter::token_bucket::LUA_SCRIPT)
                    .key(&bucket_key)
                    .arg(cfg.max_tokens)
                    .arg(cfg.refill_rate)
                    .arg(now)
                    .arg(1u64)
                    .arg(cfg.key_ttl_seconds())
                    .invoke_async(&mut conn)
                    .await?
            }
            RateLimiter::SlidingWindow(cfg) => {
                let window_key = format!("rl:sw:{client_key}");
                redis::Script::new(crate::limiter::sliding_window::LUA_SCRIPT)
                    .key(&window_key)
                    .arg(cfg.max_requests)
                    .arg(cfg.window_size_ms)
                    .arg(now)
                    .arg(cfg.key_ttl_seconds())
                    .invoke_async(&mut conn)
                    .await?
            }
        };

        Ok(parse_script_result(result))
    }

    pub async fn ping(&self) -> Result<(), StoreError> {
        let mut conn = self.conn.clone();
        let _: () = redis::cmd("PING").query_async(&mut conn).await?;
        Ok(())
    }
}
