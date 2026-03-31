# Benchmarks

Load tested with [k6](https://k6.io/) against the release binary (`cargo build --release`).

## Test Environment

| Component | Details |
|---|---|
| CPU | Apple M1 Pro |
| RAM | 16 GB |
| OS | macOS 26.3.1 (Darwin, arm64) |
| Rust | Edition 2024, release profile |
| Redis | 7.4.8 (Docker, default config, no memory limit) |
| k6 | v1.7.1 |
| Network | localhost (server + Redis + k6 on same machine) |

## Results Summary

| Metric | Value |
|---|---|
| Peak throughput | **45,654 req/s** |
| Avg latency (steady state) | **2.14 ms** |
| p95 latency | **3.24 ms** |
| p99 latency | **4.59 ms** |
| Max latency | 31.46 ms |
| 429 response latency (avg) | **1.19 ms** |

## Test 1: Throughput (Ramp to 500 VUs)

Ramps from 0 to 500 virtual users over 60s to find the throughput ceiling. Each VU gets a unique IP via `X-Forwarded-For` to avoid rate limit collisions.

```
Scenario: 0→50 (10s) → 50→200 (20s) → 200→500 (20s) → 500→0 (10s)

http_reqs............: 2,679,208  44,652 req/s
http_req_duration....: avg=4.5ms  med=3.77ms  p(90)=8.74ms  p(95)=10.11ms
```

The server sustains **44K+ req/s** even at 500 concurrent connections. Latency stays under 11ms at p95 during peak load.

## Test 2: Latency (100 VUs, Steady State)

100 VUs hammering the server for 30s. Measures stable-state latency when the system isn't being pushed to its limits.

```
Scenario: 100 VUs for 30s

http_reqs............: 1,369,700  45,654 req/s
http_req_duration....: avg=2.14ms  med=2.03ms  p(90)=2.87ms  p(95)=3.24ms  p(99)=4.59ms
```

At steady state the server handles **45K req/s with p99 under 5ms**. The Lua script + Redis round trip is the dominant cost, and it stays fast because the script is atomic and avoids any locking.

## Test 3: Sustained Overload (50 VUs, 5 IPs)

50 VUs share only 5 IP addresses — buckets drain instantly and almost every request gets a 429. Tests how the server behaves when it's actively rejecting traffic.

```
Scenario: 50 VUs for 30s, 5 unique client IPs

http_reqs...........: 1,208,082  40,267 req/s
requests_allowed....: 345        11.5/s
requests_denied.....: 1,207,737  40,255 req/s
http_req_duration...: avg=1.19ms  med=1.13ms  p(90)=1.65ms  p(95)=1.86ms
```

Key takeaway: **429 responses are cheaper than 200s** (1.19ms vs 2.14ms avg) because the Lua script short-circuits when no tokens are available. The server stays responsive even under abusive load — it doesn't degrade, it just says "no" faster.

The token refill math works correctly: with `refill_rate=2` tokens/sec across 5 IPs, we expect ~10 allowed req/s. Observed: **11.5/s** — right on target.

## Running Benchmarks

```bash
# Start Redis
docker compose up -d

# Build release binary
cargo build --release

# Start server (suppress info logs for clean benchmarking)
RUST_LOG=warn ./target/release/throttle &

# Run individual benchmarks
k6 run benchmarks/throughput.js
k6 run benchmarks/latency.js
k6 run benchmarks/overload.js

# Stop server
pkill -f "target/release/throttle"
```
