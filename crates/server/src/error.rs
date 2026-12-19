use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};

/// The code is a word the web interface translates.
#[derive(Debug)]
pub struct ApiError(pub StatusCode, pub &'static str);

pub const FORBIDDEN: ApiError = ApiError(StatusCode::FORBIDDEN, "forbidden");
pub const NOT_FOUND: ApiError = ApiError(StatusCode::NOT_FOUND, "not_found");
pub const UNAUTHORIZED: ApiError = ApiError(StatusCode::UNAUTHORIZED, "unauthorized");

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(serde_json::json!({ "error": self.1 }))).into_response()
    }
}

/// Details go to the log only.
impl From<anyhow::Error> for ApiError {
    fn from(error: anyhow::Error) -> Self {
        tracing::error!("{error:#}");
        Self(StatusCode::INTERNAL_SERVER_ERROR, "internal")
    }
}
