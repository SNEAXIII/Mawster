//! Pieces of the OpenAPI document that are not owned by any single domain.

use serde::Serialize;
use utoipa::openapi::security::{HttpAuthScheme, HttpBuilder, SecurityScheme};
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
        Self { message: message.into() }
    }
}

/// Declares the bearer scheme once, so each protected route only references it by name.
pub struct SecurityAddon;

impl Modify for SecurityAddon {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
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

/// One tag for every route of a controller, set once at the top of its file.
pub trait Tagged {
    #[must_use]
    fn tagged(self, tag: &str) -> Self;
}

impl<S: Send + Sync + Clone + 'static> Tagged for utoipa_axum::router::OpenApiRouter<S> {
    fn tagged(mut self, tag: &str) -> Self {
        for item in self.get_openapi_mut().paths.paths.values_mut() {
            let operations = [
                &mut item.get, &mut item.put, &mut item.post, &mut item.delete,
                &mut item.options, &mut item.head, &mut item.patch, &mut item.trace,
            ];
            for operation in operations.into_iter().flatten() {
                operation.tags = Some(vec![tag.to_owned()]);
            }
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
