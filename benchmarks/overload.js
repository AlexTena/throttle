import http from "k6/http";
import { check } from "k6";
import { Counter } from "k6/metrics";

const allowed = new Counter("requests_allowed");
const denied = new Counter("requests_denied");

// Sustained overload: few IPs, many requests — most should hit 429.
export const options = {
  vus: 50,
  duration: "30s",
};

export default function () {
  // Only 5 unique IPs so buckets drain fast
  const ip = `10.0.0.${__VU % 5}`;
  const res = http.get("http://127.0.0.1:3000/api/resource", {
    headers: { "X-Forwarded-For": ip },
  });

  if (res.status === 200) {
    allowed.add(1);
  } else if (res.status === 429) {
    denied.add(1);
  }

  check(res, {
    "valid response": (r) => r.status === 200 || r.status === 429,
  });
}
