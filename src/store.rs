use redis::Client;
use redis::aio::ConnectionManager;

use crate::limiter::{LUA_SCRIPT, RateLimitResult, TokenBucketConfig, now_ms, parse_script_result};

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("Redis error: {0}")]
    Redis(#[from] redis::RedisError),
}

#[derive(Clone)]
pub struct RedisStore {
    conn: ConnectionManager,
    config: TokenBucketConfig,
}

impl RedisStore {
    pub async fn new(redis_url: &str, config: TokenBucketConfig) -> Result<Self, StoreError> {
        let client = Client::open(redis_url)?;
        let conn = ConnectionManager::new(client).await?;
        Ok(Self { conn, config })
    }

    pub async fn check_rate_limit(&self, client_key: &str) -> Result<RateLimitResult, StoreError> {
        let mut conn = self.conn.clone();
        let bucket_key = format!("rl:{client_key}");

        let result: Vec<u64> = redis::Script::new(LUA_SCRIPT)
            .key(&bucket_key)
            .arg(self.config.max_tokens)
            .arg(self.config.refill_rate)
            .arg(now_ms())
            .arg(1u64) // tokens to consume
            .arg(self.config.key_ttl_seconds())
            .invoke_async(&mut conn)
            .await?;

        Ok(parse_script_result(result))
    }

    pub async fn ping(&self) -> Result<(), StoreError> {
        let mut conn = self.conn.clone();
        let _: () = redis::cmd("PING").query_async(&mut conn).await?;
        Ok(())
    }
}
