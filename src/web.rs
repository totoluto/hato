use axum::{
	http::{HeaderValue, StatusCode, Uri, header},
	response::{IntoResponse, Response},
};
use rust_embed::Embed;

/// The web interface, built by Vite into `web/dist` and compiled into the binary.
#[derive(Embed)]
#[folder = "web/dist"]
#[allow_missing = true]
struct Assets;

/// Files by path; every other path gets `index.html` so the React router can handle it.
pub async fn static_files(uri: Uri) -> Response {
	let path = uri.path().trim_start_matches('/');
	if path.starts_with("api/") || path.starts_with("v1/") {
		return StatusCode::NOT_FOUND.into_response();
	}
	match Assets::get(path) {
		Some(file) => {
			let mime = mime_guess::from_path(path).first_or_octet_stream();
			// Vite puts a content hash into every file name under assets/.
			let cache = if path.starts_with("assets/") {
				"public, max-age=31536000, immutable"
			} else {
				"no-cache"
			};
			let mut response = file.data.into_owned().into_response();
			let headers = response.headers_mut();
			headers.insert(
				header::CONTENT_TYPE,
				HeaderValue::from_str(mime.as_ref()).expect("mime type is ASCII"),
			);
			headers.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
			response
		}
		None => match Assets::get("index.html") {
			Some(index) => {
				let mut response = index.data.into_owned().into_response();
				response
					.headers_mut()
					.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8"));
				response
					.headers_mut()
					.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
				response
			}
			None => (StatusCode::NOT_FOUND, "The web interface wasn't built into this binary.").into_response(),
		},
	}
}
