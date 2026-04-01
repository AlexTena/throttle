#[derive(Debug, Clone)]
pub struct SlidingWindowConfig {
    pub max_requests: u64,
    pub window_size_ms: u64,
}

impl SlidingWindowConfig {
    pub fn key_ttl_seconds(&self) -> u64 {
        // Two full windows plus buffer
        (self.window_size_ms / 1000) * 2 + 10
    }
}

/// Uses a single hash per client with fields: w (current window number),
/// c (current window count), pc (previous window count).
/// Weights the previous window's count by how much of it still overlaps,
/// giving a smooth rate estimate without the hard edges of fixed windows.
pub const LUA_SCRIPT: &str = r#"
local key = KEYS[1]
local max_requests = tonumber(ARGV[1])
local window_size_ms = tonumber(ARGV[2])
local now_ms = tonumber(ARGV[3])
local ttl_seconds = tonumber(ARGV[4])

local current_window = math.floor(now_ms / window_size_ms)

local data = redis.call('HMGET', key, 'w', 'c', 'pc')
local stored_window = tonumber(data[1])
local curr_count = tonumber(data[2]) or 0
local prev_count = tonumber(data[3]) or 0

if stored_window == nil then
    curr_count = 0
    prev_count = 0
elseif stored_window < current_window - 1 then
    curr_count = 0
    prev_count = 0
elseif stored_window == current_window - 1 then
    prev_count = curr_count
    curr_count = 0
end

local elapsed_in_window = now_ms - (current_window * window_size_ms)
local weight = 1 - (elapsed_in_window / window_size_ms)
local estimate = prev_count * weight + curr_count

local allowed = 0
if estimate < max_requests then
    allowed = 1
    curr_count = curr_count + 1
end

redis.call('HSET', key, 'w', current_window, 'c', curr_count, 'pc', prev_count)
redis.call('EXPIRE', key, ttl_seconds)

local remaining = math.max(0, math.floor(max_requests - (prev_count * weight + curr_count)))

local reset_at_ms = (current_window + 1) * window_size_ms
local reset_at = math.ceil(reset_at_ms / 1000)
local retry_after = 0
if allowed == 0 then
    retry_after = math.max(1, math.ceil((reset_at_ms - now_ms) / 1000))
end

return {allowed, remaining, max_requests, reset_at, retry_after}
"#;
