import http from "k6/http";
import { check } from "k6";

// Ramp up to max VUs to find throughput ceiling.
// Each VU uses a unique X-Forwarded-For so rate limits don't interfere.
export const options = {
  stages: [
    { duration: "10s", target: 50 },
    { duration: "20s", target: 200 },
    { duration: "20s", target: 500 },
    { duration: "10s", target: 0 },
  ],
  thresholds: {
    http_req_failed: ["rate<0.01"],
  },
};

export default function () {
  const res = http.get("http://127.0.0.1:3000/api/resource", {
    headers: { "X-Forwarded-For": `10.0.${(__VU % 256)}.${__VU >> 8}` },
  });
  check(res, { "status is 200": (r) => r.status === 200 });
}
