//! `GET /metrics`: the two series `prometheus-fastapi-instrumentator` exposes by default.
// ponytail: hand-rolled; swap for a Prometheus crate once the port is done.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::Instant;

use axum::extract::{MatchedPath, Request};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use http::header::CONTENT_TYPE;

const BUCKETS: [f64; 3] = [0.1, 0.5, 1.0];

#[derive(Default)]
struct Histogram {
    buckets: [u64; BUCKETS.len()],
    count: u64,
    sum: f64,
}

#[derive(Default)]
struct Registry {
    /// `(handler, method, status class)` → requests.
    totals: BTreeMap<(String, String, String), u64>,
    /// `(handler, method)` → latency.
    durations: BTreeMap<(String, String), Histogram>,
}

static REGISTRY: LazyLock<Mutex<Registry>> = LazyLock::new(Mutex::default);

pub async fn track(request: Request, next: Next) -> Response {
    let handler = request
        .extensions()
        .get::<MatchedPath>()
        .map_or_else(|| "none".to_owned(), |p| p.as_str().to_owned());
    let method = request.method().to_string();
    let started = Instant::now();
    let response = next.run(request).await;
    let elapsed = started.elapsed().as_secs_f64();
    let status = format!("{}xx", response.status().as_u16() / 100);

    let mut registry = REGISTRY.lock().unwrap_or_else(PoisonError::into_inner);
    *registry
        .totals
        .entry((handler.clone(), method.clone(), status))
        .or_default() += 1;
    let histogram = registry.durations.entry((handler, method)).or_default();
    for (count, bound) in histogram.buckets.iter_mut().zip(BUCKETS) {
        if elapsed <= bound {
            *count += 1;
        }
    }
    histogram.count += 1;
    histogram.sum += elapsed;
    drop(registry);
    response
}

pub async fn render() -> impl IntoResponse {
    let registry = REGISTRY.lock().unwrap_or_else(PoisonError::into_inner);
    let mut out = String::new();
    out.push_str(
        "# HELP http_requests_total Total number of requests by method, status and handler.\n",
    );
    out.push_str("# TYPE http_requests_total counter\n");
    for ((handler, method, status), n) in &registry.totals {
        let _ = writeln!(
            out,
            "http_requests_total{{handler=\"{handler}\",method=\"{method}\",status=\"{status}\"}} {n}.0"
        );
    }
    out.push_str(
        "# HELP http_request_duration_seconds Latency with only few buckets by handler.\n",
    );
    out.push_str("# TYPE http_request_duration_seconds histogram\n");
    for ((handler, method), h) in &registry.durations {
        let labels = format!("handler=\"{handler}\",method=\"{method}\"");
        for (bound, n) in BUCKETS.iter().zip(h.buckets) {
            let _ = writeln!(
                out,
                "http_request_duration_seconds_bucket{{{labels},le=\"{bound:?}\"}} {n}.0"
            );
        }
        let _ = writeln!(
            out,
            "http_request_duration_seconds_bucket{{{labels},le=\"+Inf\"}} {}.0",
            h.count
        );
        let _ = writeln!(
            out,
            "http_request_duration_seconds_count{{{labels}}} {}.0",
            h.count
        );
        let _ = writeln!(
            out,
            "http_request_duration_seconds_sum{{{labels}}} {}",
            h.sum
        );
    }
    drop(registry);
    (
        [(CONTENT_TYPE, "text/plain; version=0.0.4; charset=utf-8")],
        out,
    )
}
