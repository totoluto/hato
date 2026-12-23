use axum::{
	Json,
	http::{HeaderValue, StatusCode, header},
	response::{IntoResponse, Response},
};
use serde_json::json;

/// An error answer: `{"error": code, "message": text}`. Codes are part of the contract (docs/CONTRACT.md).
#[derive(Debug)]
pub struct ApiError {
	pub status: StatusCode,
	pub code: &'static str,
	pub message: String,
	pub retry_after: Option<i64>,
}

impl ApiError {
	pub fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
		Self {
			status,
			code,
			message: message.into(),
			retry_after: None,
		}
	}

	pub fn bad_request(message: impl Into<String>) -> Self {
		Self::new(StatusCode::BAD_REQUEST, "invalid_request", message)
	}

	pub fn not_found(message: impl Into<String>) -> Self {
		Self::new(StatusCode::NOT_FOUND, "not_found", message)
	}

	pub fn unauthorized() -> Self {
		Self::new(StatusCode::UNAUTHORIZED, "unauthorized", "Sign in first.")
	}

	pub fn rate_limited(retry_after: i64) -> Self {
		Self {
			retry_after: Some(retry_after.max(1)),
			..Self::new(StatusCode::TOO_MANY_REQUESTS, "rate_limited", "Too many requests, try again later.")
		}
	}
}

impl IntoResponse for ApiError {
	fn into_response(self) -> Response {
		let mut response = (self.status, Json(json!({"error": self.code, "message": self.message}))).into_response();
		if let Some(seconds) = self.retry_after {
			response.headers_mut().insert(header::RETRY_AFTER, HeaderValue::from(seconds));
		}
		response
	}
}

/// Database and other unexpected failures: logged here, answered without details.
impl From<sqlx::Error> for ApiError {
	fn from(err: sqlx::Error) -> Self {
		tracing::error!(error = %err, "database error");
		Self::new(StatusCode::INTERNAL_SERVER_ERROR, "internal", "Something went wrong.")
	}
}

pub type ApiResult<T> = Result<T, ApiError>;
