//! `AuditedRoute`: one Admin Audit Entry per admin call, 401/403 included.
//!
//! A route layer: it buffers the request body, lets the handler run, then writes the entry on
//! its own connection, so the entry survives a rollback of the audited action.

use std::marker::PhantomData;
use std::sync::{Arc, Mutex};

use axum::body::{Body, to_bytes};
use axum::extract::{FromRequestParts, MatchedPath, RawPathParams, Request};
use axum::middleware::Next;
use axum::response::Response;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};
use sqlx::PgPool;
use uuid::Uuid;
use validator::Validate;

use crate::enums::role::Role;
use crate::shared::pyjson;

const MAX_DETAILS_BYTES: usize = 8 * 1024;
const MAX_BODY_RAW_BYTES: usize = 2048;

#[derive(Debug, Default)]
struct AuditCtx {
    user: Option<(Uuid, Role)>,
    is_admin: bool,
}

/// Filled by the admin extractors while the handler resolves its arguments.
#[derive(Debug, Clone, Default)]
pub struct AuditSlot(Arc<Mutex<AuditCtx>>);

impl AuditSlot {
    pub fn set_user(&self, user_id: Uuid, role: Role) {
        if let Ok(mut ctx) = self.0.lock() {
            ctx.user = Some((user_id, role));
        }
    }

    pub fn set_admin(&self) {
        if let Ok(mut ctx) = self.0.lock() {
            ctx.is_admin = true;
        }
    }

    fn snapshot(&self) -> (Option<(Uuid, Role)>, bool) {
        self.0
            .lock()
            .map_or_else(|_| (None, false), |ctx| (ctx.user, ctx.is_admin))
    }
}

/// How the route's body model reads a payload: `None` when it would refuse it.
pub trait BodyModel: Send + Sync + 'static {
    /// `None`: the route takes no body at all.
    fn dump(parsed: &Value) -> Option<Option<Value>>;
}

/// A route without a body model.
pub struct NoBody;

impl BodyModel for NoBody {
    fn dump(_: &Value) -> Option<Option<Value>> {
        None
    }
}

/// A route whose body is `T`: what it accepts, re-serialized with its defaults.
pub struct Dto<T>(PhantomData<T>);

impl<T> BodyModel for Dto<T>
where
    T: DeserializeOwned + Serialize + Validate + Send + Sync + 'static,
{
    fn dump(parsed: &Value) -> Option<Option<Value>> {
        let dumped = serde_json::from_value::<T>(parsed.clone())
            .ok()
            .filter(|value| value.validate().is_ok())
            .and_then(|value| serde_json::to_value(value).ok());
        Some(dumped)
    }
}

#[derive(Clone)]
pub struct Audit {
    pool: PgPool,
}

impl Audit {
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

/// The middleware itself: `axum::middleware::from_fn_with_state(Audit, audited::<Dto<T>>)`.
pub async fn audited<M: BodyModel>(
    axum::extract::State(audit): axum::extract::State<Audit>,
    request: Request,
    next: Next,
) -> Response {
    let method = request.method().as_str().to_owned();
    let route = request.extensions().get::<MatchedPath>().map_or_else(
        || request.uri().path().to_owned(),
        |m| m.as_str().to_owned(),
    );
    let query = query_dict(request.uri().query().unwrap_or_default());

    let slot = AuditSlot::default();
    let (mut parts, body) = request.into_parts();
    let path: Map<String, Value> = RawPathParams::from_request_parts(&mut parts, &())
        .await
        .map_or_else(
            |_| Map::new(),
            |params| {
                params
                    .iter()
                    .map(|(key, value)| (key.to_owned(), Value::String(value.to_owned())))
                    .collect()
            },
        );
    parts.extensions.insert(slot.clone());
    let bytes = to_bytes(body, usize::MAX).await.unwrap_or_default();
    let request = Request::from_parts(parts, Body::from(bytes.clone()));

    let response = next.run(request).await;
    let status = response.status().as_u16();
    if method == "GET" && status < 400 {
        return response;
    }
    let (parts, body) = response.into_parts();
    let response_bytes = to_bytes(body, usize::MAX).await.unwrap_or_default();

    let (user, is_admin) = slot.snapshot();
    let details = is_admin.then(|| {
        let mut details = Map::new();
        details.insert("path".into(), Value::Object(path));
        details.insert("query".into(), Value::Object(query));
        if let Some(id) = serde_json::from_slice::<Value>(&response_bytes)
            .ok()
            .and_then(|payload| payload.get("id").cloned())
        {
            details.insert("response_id".into(), id);
        }
        for (key, value) in body_details::<M>(&bytes) {
            details.insert(key, value);
        }
        let size = pyjson::dumps(&Value::Object(details.clone()), false).len();
        if size <= MAX_DETAILS_BYTES {
            return Value::Object(details);
        }
        let mut kept = Map::new();
        kept.insert("truncated".into(), Value::Bool(true));
        if let Some(raw) = details.get("body_raw") {
            kept.insert("body_raw".into(), raw.clone());
        }
        Value::Object(kept)
    });

    let pool = audit.pool.clone();
    if let Err(error) = record(&pool, user, &method, &route, status, details.as_ref()).await {
        tracing::error!(%error, %method, %route, "Admin audit entry lost");
    }
    Response::from_parts(parts, Body::from(response_bytes))
}

async fn record(
    pool: &PgPool,
    user: Option<(Uuid, Role)>,
    method: &str,
    route: &str,
    status: u16,
    details: Option<&Value>,
) -> sqlx::Result<()> {
    sqlx::query!(
        r"
        INSERT INTO
            admin_audit_entry (
                id, created_at, user_id, role, method, route, status_code, details
            )
        VALUES ($1, now(), $2, $3, $4, $5, $6, $7::text::json)
        ",
        Uuid::now_v7(),
        user.map(|(id, _)| id),
        user.map(|(_, role)| role) as Option<Role>,
        method,
        route,
        i32::from(status),
        details.map(|value| pyjson::dumps(value, true))
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// `dict(request.query_params)`: the last value of a repeated key wins.
fn query_dict(raw: &str) -> Map<String, Value> {
    let mut map = Map::new();
    for (key, value) in form_urlencoded_pairs(raw) {
        map.insert(key, Value::String(value));
    }
    map
}

fn form_urlencoded_pairs(raw: &str) -> Vec<(String, String)> {
    serde_html_form::from_str::<Vec<(String, String)>>(raw).unwrap_or_default()
}

/// `body` holds what the DTO accepts, `body_raw` a suspicious payload as text.
fn body_details<M: BodyModel>(data: &[u8]) -> Vec<(String, Value)> {
    if data.is_empty() {
        return Vec::new();
    }
    let Ok(parsed) = serde_json::from_slice::<Value>(data) else {
        return vec![(
            "body_raw".into(),
            Value::String(cut(&String::from_utf8_lossy(data))),
        )];
    };
    let raw = ("body_raw".to_owned(), Value::String(raw_text(&parsed)));
    let Some(dumped) = M::dump(&parsed) else {
        return vec![raw];
    };
    let count = |items: &Vec<Value>| ("body".to_owned(), json!({ "count": items.len() }));
    match (&parsed, dumped) {
        (Value::Array(items), None) => vec![count(items), raw],
        (_, None) => vec![raw],
        (Value::Array(items), Some(Value::Array(dumped))) => {
            let outside = items.iter().zip(&dumped).any(|(p, d)| outside_dto(p, d));
            let mut out = vec![count(items)];
            if outside {
                out.push(raw);
            }
            out
        }
        (_, Some(mut dumped)) => {
            let outside = outside_dto(&parsed, &dumped);
            if let Value::Object(map) = &mut dumped {
                map.shift_remove("reason");
            }
            let mut out = vec![("body".to_owned(), dumped)];
            if outside {
                out.push(raw);
            }
            out
        }
    }
}

fn outside_dto(parsed: &Value, dumped: &Value) -> bool {
    match (parsed, dumped) {
        (Value::Object(parsed), Value::Object(dumped)) => {
            parsed.keys().any(|key| !dumped.contains_key(key))
        }
        _ => false,
    }
}

fn raw_text(parsed: &Value) -> String {
    let kept = match parsed {
        Value::Object(map) => Value::Object(
            map.iter()
                .filter(|(key, _)| key.as_str() != "reason")
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect(),
        ),
        other => other.clone(),
    };
    cut(&pyjson::dumps(&kept, true))
}

/// `text.encode()[:2048].decode(errors="ignore")`: a character cut in half is dropped.
fn cut(text: &str) -> String {
    let mut end = text.len().min(MAX_BODY_RAW_BYTES);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_owned()
}
