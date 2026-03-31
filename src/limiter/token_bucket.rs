use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, serde::Serialize)]
pub struct RateLimitResult {
    pub allowed: bool,
    pub remaining: u64,
    pub limit: u64,
    pub reset_at: u64,
    pub retry_after: u64,
}

#[derive(Debug, Clone)]
pub struct TokenBucketConfig {
    pub max_tokens: u64,
    pub refill_rate: u64,
}

impl TokenBucketConfig {
    /// TTL for Redis keys: enough time for a full refill plus a buffer.
    pub fn key_ttl_seconds(&self) -> u64 {
        self.max_tokens.div_ceil(self.refill_rate) + 10
    }
}

/// Atomic Lua script that runs the entire check-and-update in a single Redis
/// call, so concurrent requests against the same bucket never race.
pub const LUA_SCRIPT: &str = r#"
local key = KEYS[1]
local max_tokens = tonumber(ARGV[1])
local refill_rate = tonumber(ARGV[2])
local now_ms = tonumber(ARGV[3])
local tokens_to_consume = tonumber(ARGV[4])
local ttl_seconds = tonumber(ARGV[5])

local data = redis.call('HMGET', key, 'tokens', 'last_refill_ms')
local tokens = tonumber(data[1])
local last_refill_ms = tonumber(data[2])

if tokens == nil then
    tokens = max_tokens
    last_refill_ms = now_ms
end

local elapsed_ms = now_ms - last_refill_ms
local refill = math.floor(elapsed_ms * refill_rate / 1000)
if refill > 0 then
    tokens = math.min(max_tokens, tokens + refill)
    last_refill_ms = now_ms
end

local allowed = 0
if tokens >= tokens_to_consume then
    tokens = tokens - tokens_to_consume
    allowed = 1
end

redis.call('HSET', key, 'tokens', tokens, 'last_refill_ms', last_refill_ms)
redis.call('EXPIRE', key, ttl_seconds)

local reset_at = now_ms / 1000 + math.ceil((max_tokens - tokens) / refill_rate)
local retry_after = 0
if allowed == 0 then
    retry_after = math.ceil((tokens_to_consume - tokens) / refill_rate)
end

return {allowed, tokens, max_tokens, math.floor(reset_at), retry_after}
"#;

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
