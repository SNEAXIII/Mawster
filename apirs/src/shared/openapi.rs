//! Pieces of the OpenAPI document that are not owned by any single domain.

use serde::Serialize;
use utoipa::openapi::path::Operation;
use utoipa::openapi::security::{HttpAuthScheme, HttpBuilder, SecurityScheme};
use utoipa::openapi::{ContentBuilder, OpenApi, Ref, RefOr, Response, ResponseBuilder};
use utoipa::{Modify, ToSchema};

/// Every error response has this shape, whatever the status code.
#[derive(Debug, Serialize, ToSchema)]
pub struct ErrorResponse {
    /// Human-readable reason, already translated.
    #[schema(example = "Ce pseudo est déjà pris")]
    pub message: String,
}

/// A 422 from body, query or path validation: one entry per failing field.
#[derive(Debug, Serialize, ToSchema)]
pub struct ValidationErrorResponse {
    #[schema(example = "Erreur lors de la validation")]
    pub message: String,
    /// Keyed by field name: `{"type": "missing", "message": "Field required"}`.
    #[schema(value_type = Object)]
    pub errors: serde_json::Map<String, serde_json::Value>,
}

/// A success that only says what happened.
#[derive(Debug, Serialize, ToSchema)]
pub struct MessageResponse {
    pub message: String,
}

impl MessageResponse {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

/// Declares the bearer scheme once, so each protected route only references it by name.
pub struct SecurityAddon;

impl Modify for SecurityAddon {
    fn modify(&self, openapi: &mut OpenApi) {
        // `components` may still be empty when this runs.
        let components = openapi.components.get_or_insert_with(Default::default);

        components.add_security_scheme(
            "bearer",
            SecurityScheme::Http(
                HttpBuilder::new()
                    .scheme(HttpAuthScheme::Bearer)
                    .bearer_format("JWT")
                    .description(Some(
                        "The value of the mawster_access cookie a sign-in sets; browsers send the cookie itself",
                    ))
                    .build(),
            ),
        );
    }
}

fn operations_mut(openapi: &mut OpenApi) -> impl Iterator<Item = &mut Operation> {
    openapi.paths.paths.values_mut().flat_map(|item| {
        [
            &mut item.get,
            &mut item.put,
            &mut item.post,
            &mut item.delete,
            &mut item.options,
            &mut item.head,
            &mut item.patch,
            &mut item.trace,
        ]
        .into_iter()
        .flatten()
    })
}

fn error_response(description: &str, schema: &str) -> RefOr<Response> {
    let content = ContentBuilder::new()
        .schema(Some(Ref::from_schema_name(schema)))
        .build();
    ResponseBuilder::new()
        .description(description)
        .content("application/json", content)
        .build()
        .into()
}

/// The errors a route gets from its extractors: 401 unless it is public (`security(())`), 422 when
/// it takes a JSON body. A route that documents one itself keeps its own text.
pub fn document_extractor_errors(openapi: &mut OpenApi) {
    for operation in operations_mut(openapi) {
        let responses = &mut operation.responses.responses;
        if operation.security.is_none() {
            responses.entry("401".to_owned()).or_insert_with(|| {
                error_response("Missing, invalid or expired token", "ErrorResponse")
            });
        }
        if matches!(&operation.request_body, Some(RefOr::T(body)) if body.content.contains_key("application/json"))
        {
            responses
                .entry("422".to_owned())
                .or_insert_with(|| error_response("Invalid body", "ValidationErrorResponse"));
        }
    }
}

/// One tag for every route of a controller, set once at the top of its file.
pub trait Tagged {
    #[must_use]
    fn tagged(self, tag: &str) -> Self;
}

impl<S: Send + Sync + Clone + 'static> Tagged for utoipa_axum::router::OpenApiRouter<S> {
    fn tagged(mut self, tag: &str) -> Self {
        for operation in operations_mut(self.get_openapi_mut()) {
            operation.tags = Some(vec![tag.to_owned()]);
        }
        self
    }
}

/// `{"ok": true}`: an action that returns nothing else.
#[derive(Debug, Serialize, ToSchema)]
pub struct OkResponse {
    pub ok: bool,
}

impl OkResponse {
    pub const fn new() -> Self {
        Self { ok: true }
    }
}

impl Default for OkResponse {
    fn default() -> Self {
        Self::new()
    }
}
