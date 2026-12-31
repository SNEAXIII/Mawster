//! `Path`, `Query` and `Body` (JSON) that fail the way `api/` does: a 422 with an `errors` map.
//!
//! The front and the integration suite only read the status; the list keeps the shape honest.

use axum::extract::path::ErrorKind;
use axum::extract::rejection::{JsonRejection, PathRejection};
use axum::extract::{FromRequest, FromRequestParts, Request};
use http::request::Parts;
use serde::de::DeserializeOwned;
use serde_json::json;
use validator::Validate;

use crate::shared::error::ApiError;

/// A path segment that does not parse.
#[derive(Debug, Clone, Copy)]
pub struct Path<T>(pub T);

impl<T, S> FromRequestParts<S> for Path<T>
where
    T: DeserializeOwned + Send,
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        axum::extract::Path::<T>::from_request_parts(parts, state)
            .await
            .map(|axum::extract::Path(value)| Self(value))
            .map_err(|rejection| {
                out_of_range(&rejection).unwrap_or_else(|| invalid("path", &rejection.body_text()))
            })
    }
}

/// FastAPI's `Path(ge=, le=)` error, under the segment's name, for a value `path_dto::Bounded` refused.
fn out_of_range(rejection: &PathRejection) -> Option<ApiError> {
    let PathRejection::FailedToDeserializePathParams(error) = rejection else {
        return None;
    };
    let ErrorKind::DeserializeError { key, message, .. } = error.kind() else {
        return None;
    };
    let kind = if message.starts_with("Input should be greater") {
        "greater_than_equal"
    } else if message.starts_with("Input should be less") {
        "less_than_equal"
    } else {
        return None;
    };
    let mut errors = serde_json::Map::new();
    errors.insert(key.clone(), json!({ "type": kind, "message": message }));
    Some(ApiError::Invalid(errors))
}

/// A query string that does not parse.
#[derive(Debug, Clone, Copy)]
pub struct Query<T>(pub T);

impl<T, S> FromRequestParts<S> for Query<T>
where
    T: DeserializeOwned + Validate + Send,
    S: Send + Sync,
{
    type Rejection = ApiError;

    /// Nothing to await: the query string is already in `parts`.
    fn from_request_parts(
        parts: &mut Parts,
        _state: &S,
    ) -> impl Future<Output = Result<Self, Self::Rejection>> + Send {
        std::future::ready(parse_query(parts.uri.query().unwrap_or_default()))
    }
}

/// serde_html_form: repeated keys (`?id=a&id=b`) land in a `Vec`, as FastAPI's `list[...]` does.
fn parse_query<T: DeserializeOwned + Validate>(raw: &str) -> Result<Query<T>, ApiError> {
    let value: T =
        serde_html_form::from_str(raw).map_err(|error| invalid("query", &error.to_string()))?;
    value.validate()?;
    Ok(Query(value))
}

/// A JSON body, parsed then validated.
#[derive(Debug, Clone, Copy)]
pub struct Body<T>(pub T);

impl<T, S> FromRequest<S> for Body<T>
where
    T: DeserializeOwned + Validate,
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        let axum::Json(value) = axum::Json::<T>::from_request(request, state)
            .await
            .map_err(|rejection: JsonRejection| invalid("body", &rejection.body_text()))?;
        value.validate()?;
        Ok(Self(value))
    }
}

/// The `errors` map for a payload serde refused: keyed by the field it names, when it does.
fn invalid(location: &str, message: &str) -> ApiError {
    let field = message
        .split('`')
        .nth(1)
        .filter(|_| message.contains("field `"))
        .unwrap_or(location)
        .to_owned();
    let kind = if message.contains("missing field") {
        "missing"
    } else {
        "value_error"
    };
    let mut errors = serde_json::Map::new();
    errors.insert(field, json!({ "type": kind, "message": message }));
    ApiError::Invalid(errors)
}

/// A JSON array body whose items validate one by one.
#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
#[serde(transparent)]
pub struct ValidList<T>(pub Vec<T>);

impl<T: Validate> Validate for ValidList<T> {
    fn validate(&self) -> Result<(), validator::ValidationErrors> {
        self.0.iter().try_for_each(Validate::validate)
    }
}

/// FastAPI's lenient query booleans: `true/false`, `1/0`, `yes/no`, `on/off`.
pub mod py_bool {
    use serde::{Deserialize, Deserializer, de::Error};

    pub fn parse(raw: &str) -> Option<bool> {
        match raw.to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" | "on" | "t" | "y" => Some(true),
            "false" | "0" | "no" | "off" | "f" | "n" => Some(false),
            _ => None,
        }
    }

    pub fn option<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<bool>, D::Error> {
        let raw: Option<String> = Option::deserialize(deserializer)?;
        raw.map(|raw| {
            parse(&raw).ok_or_else(|| D::Error::custom("Input should be a valid boolean"))
        })
        .transpose()
    }

    /// A `bool = False` query parameter.
    pub fn default_false<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
        Ok(option(deserializer)?.unwrap_or(false))
    }

    pub fn required<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
        let raw = String::deserialize(deserializer)?;
        parse(&raw).ok_or_else(|| D::Error::custom("Input should be a valid boolean"))
    }
}

/// `sanitize_text`: strip every tag (nh3 is ammonia), unescape, repeat until stable, trim.
pub fn sanitize_text(value: &str) -> Result<String, ApiError> {
    const MAX_PASSES: usize = 5;
    let mut value = value.to_owned();
    for _ in 0..MAX_PASSES {
        let cleaned = ammonia::Builder::default()
            .tags(std::collections::HashSet::new())
            .clean(&value)
            .to_string();
        let next = html_escape::decode_html_entities(&cleaned).into_owned();
        if next == value {
            return Ok(next.trim().to_owned());
        }
        value = next;
    }
    let mut errors = serde_json::Map::new();
    errors.insert(
        "content".into(),
        json!({ "type": "value_error", "message": "text is nested too deeply" }),
    );
    Err(ApiError::Invalid(errors))
}

/// Pydantic's datetime: an offset is optional, a naive value is read as UTC.
pub mod py_datetime {
    use chrono::{DateTime, NaiveDateTime, Utc};
    use serde::{Deserialize, Deserializer, de::Error};

    pub fn parse(raw: &str) -> Option<DateTime<Utc>> {
        DateTime::parse_from_rfc3339(raw)
            .map(|d| d.with_timezone(&Utc))
            .ok()
            .or_else(|| {
                NaiveDateTime::parse_from_str(raw, "%Y-%m-%dT%H:%M:%S%.f")
                    .ok()
                    .map(|n| n.and_utc())
            })
            .or_else(|| {
                NaiveDateTime::parse_from_str(raw, "%Y-%m-%d %H:%M:%S%.f")
                    .ok()
                    .map(|n| n.and_utc())
            })
    }

    pub fn option<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<DateTime<Utc>>, D::Error> {
        let raw: Option<String> = Option::deserialize(deserializer)?;
        raw.map(|r| parse(&r).ok_or_else(|| D::Error::custom("Input should be a valid datetime")))
            .transpose()
    }
}
