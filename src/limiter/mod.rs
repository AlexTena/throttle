pub mod sliding_window;
pub mod token_bucket;

pub use sliding_window::SlidingWindowConfig;
pub use token_bucket::TokenBucketConfig;

use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, serde::Serialize)]
pub struct RateLimitResult {
    pub allowed: bool,
    pub remaining: u64,
    pub limit: u64,
    pub reset_at: u64,
    pub retry_after: u64,
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock before unix epoch")
        .as_millis() as u64
}

pub fn parse_script_result(values: Vec<u64>) -> RateLimitResult {
    RateLimitResult {
        allowed: values[0] == 1,
        remaining: values[1],
        limit: values[2],
        reset_at: values[3],
        retry_after: values[4],
    }
}
