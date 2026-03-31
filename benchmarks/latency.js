import http from "k6/http";
import { check } from "k6";

// Steady-state load to measure p95/p99 latency.
export const options = {
  vus: 100,
  duration: "30s",
  thresholds: {
    http_req_duration: ["p(95)<10", "p(99)<25"],
  },
};

export default function () {
  const res = http.get("http://127.0.0.1:3000/api/resource", {
    headers: { "X-Forwarded-For": `10.0.${(__VU % 256)}.${__VU >> 8}` },
  });
  check(res, { "status is 200": (r) => r.status === 200 });
}
