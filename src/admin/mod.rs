mod api;
pub mod auth;

use axum::{
	Router,
	extract::{Request, State},
	http::{Method, StatusCode, header},
	middleware::{self, Next},
	response::{IntoResponse, Response},
};

use crate::{error::ApiError, state::SharedState};

pub fn routes(state: SharedState) -> Router<SharedState> {
	auth::routes()
		.merge(api::routes())
		.layer(middleware::from_fn_with_state(state, same_origin))
		// Admin answers (sessions, tickets, setup secrets) must not linger in a browser or proxy cache.
		.layer(middleware::map_response(|mut response: Response| async {
			response
				.headers_mut()
				.insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
			response
		}))
}

/// CSRF protection next to `SameSite=Strict`: every admin write must come from Hato's own origin.
async fn same_origin(State(state): State<SharedState>, request: Request, next: Next) -> Response {
	if matches!(*request.method(), Method::GET | Method::HEAD) {
		return next.run(request).await;
	}
	let origin = request.headers().get(header::ORIGIN).and_then(|value| value.to_str().ok());
	if origin != Some(state.config.public_url.as_str()) {
		return ApiError::new(
			StatusCode::FORBIDDEN,
			"origin_not_allowed",
			"Requests must come from Hato's own page.",
		)
		.into_response();
	}
	next.run(request).await
}
