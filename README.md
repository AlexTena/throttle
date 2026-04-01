# Throttle

A high-performance, distributed rate-limiting service built in Rust. Plugs into an API gateway to protect backend services from abuse and traffic spikes.

**45K req/s** at **p99 < 5ms** — see [BENCHMARKS.md](BENCHMARKS.md) for full results.

## Architecture

```
                ┌──────────────────────────────────────────────────┐
                │                 Axum HTTP Server                 │
 Client ───────►│                                                  │
 Request        │  ┌───────────────────────────────────────────┐   │
                │  │        Rate Limit Middleware Layer        │   │
                │  │                                           │   │
                │  │  1. Extract client IP                     │   │
                │  │     (X-Forwarded-For or direct)           │   │
                │  │                                           │   │
                │  │  2. Run rate limit check ─────────────────┼───┼──► Redis
                │  │     (Token Bucket or Sliding Window)      │   │    (distributed state)
                │  │                                           │   │
                │  │  3a. Allowed → forward to handler         │   │
                │  │  3b. Denied  → return 429                 │   │
                │  │  3c. Redis down → fail open               │   │
                │  └───────────────────────────────────────────┘   │
                │                                                  │
                │  ┌───────────────────────────────────────────┐   │
                │  │            Route Handlers                 │   │
                │  │  GET /              → health check        │   │
                │  │  GET /api/resource  → demo endpoint       │   │
                │  │  GET /api/status    → limiter stats       │   │
                │  └───────────────────────────────────────────┘   │
                └──────────────────────────────────────────────────┘
```

## Why This Design

**Atomic Lua scripts in Redis** — Each algorithm's check-and-update runs as a single Lua script inside Redis. Lua scripts execute atomically, so there are zero race conditions even when multiple server instances hit the same bucket concurrently. No distributed locks needed.

**Pluggable algorithms** — Switch between Token Bucket and Sliding Window Counter with a single env var (`ALGORITHM`). Both implement the same interface (same headers, same 429 behavior), so clients don't need to change anything.

**Fail-open on Redis errors** — If Redis is unreachable, the middleware lets requests through. It's better to temporarily allow extra traffic than to completely block all clients because the rate limiter's backing store is down.

**Standard rate limit headers** — Every response includes `X-RateLimit-Limit`, `X-RateLimit-Remaining`, and `X-RateLimit-Reset`. Denied responses also include `Retry-After`. This lets well-behaved clients self-throttle before hitting limits.

**TTL-based cleanup** — Each Redis key auto-expires, so inactive clients are garbage collected without any maintenance job.

## Algorithms

### Token Bucket (default)

Maintains a bucket of tokens per client. Each request consumes one token. Tokens refill at a constant rate up to a maximum capacity. Allows **bursts** (a client can use all tokens at once) while enforcing an **average rate** (limited by the refill rate). The standard algorithm used by AWS API Gateway, Stripe, and most production rate limiters.

```bash
ALGORITHM=token_bucket BUCKET_MAX_TOKENS=10 BUCKET_REFILL_RATE=2 cargo run
```

### Sliding Window Counter

Divides time into fixed windows and tracks request counts per window. Estimates the current rate by weighting the previous window's count by how much of it still overlaps with the current moment. This gives a **smoother rate limit** than fixed windows — no burst at window boundaries — while using minimal state (just two counters per client).

```bash
ALGORITHM=sliding_window BUCKET_MAX_TOKENS=10 WINDOW_SIZE=1 cargo run
```

## Quick Start

**Prerequisites:** Rust 1.85+, Docker (for Redis)

```bash
# Start Redis
docker compose up -d

# Run the server
cargo run

# Test the rate limiter (default: 10 requests, then 429)
for i in $(seq 1 12); do
  echo "Request $i: $(curl -s -o /dev/null -w '%{http_code}' localhost:3000/api/resource)"
done
```

## Configuration

| Variable | Default | Description |
|---|---|---|
| `REDIS_URL` | `redis://127.0.0.1:6379` | Redis connection URL |
| `HOST` | `0.0.0.0` | Server bind address |
| `PORT` | `3000` | Server port |
| `ALGORITHM` | `token_bucket` | `token_bucket` or `sliding_window` |
| `BUCKET_MAX_TOKENS` | `10` | Max tokens (token bucket) / max requests per window (sliding window) |
| `BUCKET_REFILL_RATE` | `2` | Tokens added per second (token bucket only) |
| `WINDOW_SIZE` | `1` | Window size in seconds (sliding window only) |

Create a `.env` file or set environment variables. See `.env.example`.

## Project Structure

```
throttle/
├── Cargo.toml
├── docker-compose.yml
├── .env.example
├── BENCHMARKS.md
├── benchmarks/
│   ├── throughput.js          # Ramp to 500 VUs, find throughput ceiling
│   ├── latency.js             # Steady-state p95/p99 latency
│   └── overload.js            # Sustained overload with rate-limited clients
├── src/
│   ├── main.rs              # Entrypoint: config, server start
│   ├── lib.rs               # App builder, route handlers, shared state
│   ├── config.rs            # Config struct from environment variables
│   ├── store.rs             # RedisStore: connection management, Lua script execution
│   ├── middleware.rs         # Rate limit middleware: IP extraction, headers, 429s
│   └── limiter/
│       ├── mod.rs              # Shared types: RateLimitResult, parse helpers
│       ├── token_bucket.rs    # Token Bucket: Lua script, config
│       └── sliding_window.rs  # Sliding Window Counter: Lua script, config
└── tests/
    └── integration.rs        # Integration tests against real Redis
```

## Testing

Requires a running Redis instance on `localhost:6379`.

```bash
docker compose up -d
cargo test -- --test-threads=1
```

Tests run sequentially and flush Redis between runs for isolation.


## License

MIT
