#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Algorithm {
    TokenBucket,
    SlidingWindow,
}

impl Algorithm {
    fn parse(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "sliding_window" => Self::SlidingWindow,
            _ => Self::TokenBucket,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Config {
    pub redis_url: String,
    pub host: String,
    pub port: u16,
    pub algorithm: Algorithm,
    pub bucket_max_tokens: u64,
    pub bucket_refill_rate: u64,
    pub window_size_secs: u64,
}

impl Config {
    pub fn from_env() -> Self {
        dotenvy::dotenv().ok();

        Self {
            redis_url: env_or("REDIS_URL", "redis://127.0.0.1:6379"),
            host: env_or("HOST", "0.0.0.0"),
            port: env_or("PORT", "3000").parse().unwrap_or(3000),
            algorithm: Algorithm::parse(&env_or("ALGORITHM", "token_bucket")),
            bucket_max_tokens: env_or("BUCKET_MAX_TOKENS", "10").parse().unwrap_or(10),
            bucket_refill_rate: env_or("BUCKET_REFILL_RATE", "2").parse().unwrap_or(2),
            window_size_secs: env_or("WINDOW_SIZE", "1").parse().unwrap_or(1),
        }
    }
}

fn env_or(key: &str, default: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| default.to_string())
}
