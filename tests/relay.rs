//! End to end through the real router, with a fake APNs server speaking HTTP/2 on localhost.

use std::{
	collections::HashMap,
	net::SocketAddr,
	sync::{Arc, Mutex},
};

use axum::{
	Json, Router,
	body::Body,
	extract::{Path, State, connect_info::MockConnectInfo},
	http::{HeaderMap, Request, StatusCode, header},
	response::IntoResponse,
	routing::post,
};
use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use hato::{
	config::{ApnsConfig, Config},
	state::AppState,
};
use p256::pkcs8::{EncodePrivateKey, LineEnding};
use serde_json::{Value, json};
use tower::ServiceExt;

const ORIGIN: &str = "http://hato.test";
const LIVE_TOKEN: &str = "aa00aa00aa00aa00aa00aa00aa00aa00aa00aa00aa00aa00aa00aa00aa00aa00";
const DEAD_TOKEN: &str = "dead00dead00dead00dead00dead00dead00dead00dead00dead00dead00dead";

#[derive(Clone, Default)]
struct FakeApns {
	received: Arc<Mutex<Vec<(String, HeaderMap, Value)>>>,
}

/// Like Apple: 200 for known tokens, 410 Unregistered for the dead one, 403 without a provider token.
async fn fake_push(
	State(fake): State<FakeApns>,
	Path(token): Path<String>,
	headers: HeaderMap,
	Json(body): Json<Value>,
) -> impl IntoResponse {
	let bearer = headers
		.get(header::AUTHORIZATION)
		.and_then(|value| value.to_str().ok())
		.unwrap_or("");
	fake.received.lock().unwrap().push((token.clone(), headers.clone(), body));
	if !bearer.starts_with("bearer ") && !bearer.starts_with("Bearer ") {
		return (StatusCode::FORBIDDEN, Json(json!({"reason": "MissingProviderToken"})));
	}
	if token == DEAD_TOKEN {
		return (StatusCode::GONE, Json(json!({"reason": "Unregistered", "timestamp": 0})));
	}
	(StatusCode::OK, Json(json!({})))
}

async fn start_fake_apns() -> (FakeApns, String) {
	let fake = FakeApns::default();
	let app = Router::new().route("/3/device/{token}", post(fake_push)).with_state(fake.clone());
	let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
	let url = format!("http://{}", listener.local_addr().unwrap());
	tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
	(fake, url)
}

fn test_key_pem() -> String {
	let mut bytes = [0u8; 32];
	rand::fill(&mut bytes);
	bytes[0] = 0x01; // below the curve order
	p256::SecretKey::from_slice(&bytes)
		.unwrap()
		.to_pkcs8_pem(LineEnding::LF)
		.unwrap()
		.to_string()
}

struct Harness {
	router: Router,
	state: Arc<AppState>,
	fake: FakeApns,
	cookie: Option<String>,
	ip: SocketAddr,
}

impl Harness {
	async fn new() -> Self {
		let (fake, url) = start_fake_apns().await;
		let mut ticket_keys = HashMap::new();
		ticket_keys.insert("k1".to_string(), [9u8; 32]);
		let config = Config {
			listen: "127.0.0.1:0".parse().unwrap(),
			database: ":memory:".into(),
			public_url: ORIGIN.into(),
			trust_proxy: false,
			ticket_keys,
			ticket_key_id: "k1".into(),
			data_key: [3u8; 32],
			apns: Some(ApnsConfig {
				key_pem: test_key_pem(),
				key_id: "KEY1234567".into(),
				team_id: "TEAM123456".into(),
				url_override: Some(url),
			}),
		};
		let state = hato::build_state(config).await.unwrap();
		let router = hato::router(state.clone());
		Self {
			router,
			state,
			fake,
			cookie: None,
			ip: "198.51.100.7:5000".parse().unwrap(),
		}
	}

	async fn call(&mut self, method: &str, path: &str, body: Option<Value>) -> (StatusCode, Value, HeaderMap) {
		let mut request = Request::builder().method(method).uri(path).header(header::ORIGIN, ORIGIN);
		if let Some(cookie) = &self.cookie {
			request = request.header(header::COOKIE, cookie);
		}
		let body = match body {
			Some(body) => {
				request = request.header(header::CONTENT_TYPE, "application/json");
				Body::from(body.to_string())
			}
			None => Body::empty(),
		};
		let router = self.router.clone().layer(MockConnectInfo(self.ip));
		let response = router.oneshot(request.body(body).unwrap()).await.unwrap();
		let (status, headers) = (response.status(), response.headers().clone());
		if let Some(set_cookie) = headers.get(header::SET_COOKIE).and_then(|value| value.to_str().ok()) {
			self.cookie = Some(set_cookie.split(';').next().unwrap().to_string());
		}
		let bytes = axum::body::to_bytes(response.into_body(), 1 << 20).await.unwrap();
		(status, serde_json::from_slice(&bytes).unwrap_or(Value::Null), headers)
	}

	fn code(secret_base32: &str, offset_steps: i64) -> String {
		let secret = totp_rs::Secret::try_from_base32(secret_base32).unwrap();
		let totp = totp_rs::Builder::new()
			.with_secret(secret)
			.with_account_name("admin")
			.build()
			.unwrap();
		totp.generate((hato::time::now() + offset_steps * 30) as u64).to_string()
	}

	/// Runs setup and returns the TOTP secret and the code that setup used.
	async fn set_up(&mut self, password: &str) -> (String, String) {
		let token = hato::admin::auth::issue_setup_token(&self.state.db).await.unwrap();
		let (status, totp, _) = self.call("POST", "/api/setup/totp", Some(json!({"token": token}))).await;
		assert_eq!(status, StatusCode::OK);
		let secret = totp["secret"].as_str().unwrap().to_string();
		assert!(totp["qr"].as_array().unwrap().len() >= 21, "a QR matrix");

		let code = Self::code(&secret, 0);
		let (status, _, _) = self
			.call(
				"POST",
				"/api/setup",
				Some(json!({"token": token, "password": password, "code": code})),
			)
			.await;
		assert_eq!(status, StatusCode::OK);
		(secret, code)
	}

	async fn create_app(&mut self) -> i64 {
		let (status, body, _) = self
			.call(
				"POST",
				"/api/apps",
				Some(json!({
					"bundleId": "ch.example.turtle", "name": "Turtle", "allowProduction": true, "allowSandbox": true,
					"bannerTitle": "Turtle", "bannerBody": "New notification", "ticketLimitHour": 3, "appLimitMinute": 100,
					"attestRequired": false, "enabled": true,
				})),
			)
			.await;
		assert_eq!(status, StatusCode::CREATED, "{body}");
		body["id"].as_i64().unwrap()
	}

	async fn register(&mut self, token: &str) -> String {
		let (status, body, _) = self
			.call(
				"POST",
				"/v1/register",
				Some(json!({"bundleId": "ch.example.turtle", "environment": "sandbox", "deviceToken": token})),
			)
			.await;
		assert_eq!(status, StatusCode::CREATED, "{body}");
		body["ticket"].as_str().unwrap().to_string()
	}
}

#[tokio::test]
async fn setup_login_and_the_single_admin() {
	let mut hato = Harness::new().await;
	let (_, state, _) = hato.call("GET", "/api/state", None).await;
	assert_eq!(state, json!({"setup": true, "authenticated": false}));

	let (status, _, _) = hato.call("GET", "/api/apps", None).await;
	assert_eq!(status, StatusCode::UNAUTHORIZED);

	let (status, body, _) = hato.call("POST", "/api/setup/totp", Some(json!({"token": "wrong"}))).await;
	assert_eq!(
		(status, body["error"].as_str()),
		(StatusCode::UNAUTHORIZED, Some("invalid_setup_token"))
	);

	let (secret, setup_code) = hato.set_up("correct horse battery").await;
	let (_, state, _) = hato.call("GET", "/api/state", None).await;
	assert_eq!(state, json!({"setup": false, "authenticated": true}));

	let (status, _, _) = hato.call("POST", "/api/setup/totp", Some(json!({"token": "anything"}))).await;
	assert_eq!(status, StatusCode::CONFLICT, "setup is gone after the first admin");

	hato.call("POST", "/api/logout", None).await;
	let (status, _, _) = hato.call("GET", "/api/apps", None).await;
	assert_eq!(status, StatusCode::UNAUTHORIZED);

	// The code from setup can't be used again, the next one can.
	let (status, _, _) = hato
		.call(
			"POST",
			"/api/login",
			Some(json!({"password": "correct horse battery", "code": setup_code})),
		)
		.await;
	assert_eq!(status, StatusCode::UNAUTHORIZED, "replayed code");
	let (status, _, headers) = hato
		.call(
			"POST",
			"/api/login",
			Some(json!({"password": "correct horse battery", "code": Harness::code(&secret, 1)})),
		)
		.await;
	assert_eq!(status, StatusCode::OK);
	let cookie = headers[header::SET_COOKIE].to_str().unwrap();
	assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Strict"), "{cookie}");

	let (status, sessions, _) = hato.call("GET", "/api/sessions", None).await;
	assert_eq!(status, StatusCode::OK);
	assert_eq!(sessions.as_array().unwrap().len(), 1, "logout removed the first session");
	assert_eq!(sessions[0]["current"], true);
}

#[tokio::test]
async fn setup_tokens_expire_and_stop_after_the_first_admin() {
	let mut hato = Harness::new().await;
	let token = hato::admin::auth::issue_setup_token(&hato.state.db).await.unwrap();
	sqlx::query("UPDATE setup_token SET expires_at = 0")
		.execute(&hato.state.db)
		.await
		.unwrap();
	let (status, body, _) = hato.call("POST", "/api/setup/totp", Some(json!({"token": token}))).await;
	assert_eq!(
		(status, body["error"].as_str()),
		(StatusCode::UNAUTHORIZED, Some("invalid_setup_token")),
		"an expired token"
	);

	hato.set_up("correct horse battery").await;
	let stored: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM setup_token")
		.fetch_one(&hato.state.db)
		.await
		.unwrap();
	assert_eq!(stored, 0, "setup removes its token");
	assert!(hato::admin::auth::issue_setup_token(&hato.state.db).await.is_err());
}

#[tokio::test]
async fn changing_the_password_ends_every_session() {
	let mut hato = Harness::new().await;
	let (secret, _) = hato.set_up("correct horse battery").await;
	let (status, _, headers) = hato
		.call(
			"POST",
			"/api/password",
			Some(
				json!({"currentPassword": "correct horse battery", "code": Harness::code(&secret, 1), "newPassword": "a brand new password"}),
			),
		)
		.await;
	assert_eq!(status, StatusCode::NO_CONTENT);
	assert!(headers[header::SET_COOKIE].to_str().unwrap().contains("Max-Age=0"));

	let sessions: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM session")
		.fetch_one(&hato.state.db)
		.await
		.unwrap();
	assert_eq!(sessions, 0, "this session ends too");
}

#[tokio::test]
async fn rate_limits_failed_sign_ins_per_ip_without_saying_what_was_wrong() {
	let mut hato = Harness::new().await;
	let (secret, _) = hato.set_up("correct horse battery").await;
	hato.cookie = None;

	for _ in 0..5 {
		let (status, body, _) = hato
			.call("POST", "/api/login", Some(json!({"password": "wrong password!", "code": "123456"})))
			.await;
		assert_eq!(
			(status, body["error"].as_str()),
			(StatusCode::UNAUTHORIZED, Some("invalid_credentials"))
		);
	}
	let (status, _, headers) = hato
		.call(
			"POST",
			"/api/login",
			Some(json!({"password": "correct horse battery", "code": Harness::code(&secret, 1)})),
		)
		.await;
	assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "blocked even with the right password");
	assert!(headers.contains_key(header::RETRY_AFTER));

	hato.ip = "198.51.100.8:5000".parse().unwrap();
	let (status, body, _) = hato
		.call(
			"POST",
			"/api/login",
			Some(json!({"password": "correct horse battery", "code": "000000"})),
		)
		.await;
	assert_eq!(
		body["message"], "The password or the code is wrong.",
		"a right password with a wrong code says the same"
	);
	assert_eq!(status, StatusCode::UNAUTHORIZED);
	let (status, _, _) = hato
		.call(
			"POST",
			"/api/login",
			Some(json!({"password": "correct horse battery", "code": Harness::code(&secret, 1)})),
		)
		.await;
	assert_eq!(status, StatusCode::OK, "another IP isn't blocked");
}

#[tokio::test]
async fn a_code_signs_in_once_even_when_two_sign_ins_race() {
	let mut hato = Harness::new().await;
	let (secret, _) = hato.set_up("correct horse battery").await;
	let body = json!({"password": "correct horse battery", "code": Harness::code(&secret, 1)}).to_string();
	let login = || {
		let request = Request::builder()
			.method("POST")
			.uri("/api/login")
			.header(header::ORIGIN, ORIGIN)
			.header(header::CONTENT_TYPE, "application/json")
			.body(Body::from(body.clone()))
			.unwrap();
		hato.router.clone().layer(MockConnectInfo(hato.ip)).oneshot(request)
	};

	let (first, second) = tokio::join!(login(), login());
	let mut statuses = [first.unwrap().status(), second.unwrap().status()];
	statuses.sort();
	assert_eq!(statuses, [StatusCode::OK, StatusCode::UNAUTHORIZED]);
}

#[tokio::test]
async fn admin_writes_need_hatos_own_origin() {
	let mut hato = Harness::new().await;
	hato.set_up("correct horse battery").await;
	let request = Request::builder()
		.method("POST")
		.uri("/api/logout")
		.header(header::COOKIE, hato.cookie.clone().unwrap())
		.header(header::ORIGIN, "https://evil.example")
		.body(Body::empty())
		.unwrap();
	let response = hato.router.clone().layer(MockConnectInfo(hato.ip)).oneshot(request).await.unwrap();
	assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn relays_a_push_with_the_ticket_only() {
	let mut hato = Harness::new().await;
	hato.set_up("correct horse battery").await;
	hato.create_app().await;
	let ticket = hato.register(LIVE_TOKEN).await;
	assert!(ticket.starts_with("t1.k1."));
	assert!(!ticket.contains(LIVE_TOKEN), "the device token is sealed");

	let payload = BASE64_URL_SAFE_NO_PAD.encode(b"ciphertext from the server");
	let (status, body, _) = hato
		.call(
			"POST",
			"/v1/push",
			Some(json!({"ticket": ticket, "payload": payload, "collapseId": "monitor-8"})),
		)
		.await;
	assert_eq!((status, body), (StatusCode::OK, json!({"status": "sent"})));

	let received = hato.fake.received.lock().unwrap().clone();
	let (token, headers, body) = &received[0];
	assert_eq!(token, LIVE_TOKEN);
	assert_eq!(headers["apns-topic"], "ch.example.turtle");
	assert_eq!(headers["apns-push-type"], "alert");
	assert_eq!(headers["apns-collapse-id"], "monitor-8");
	assert_eq!(body["aps"]["alert"]["body"], "New notification");
	assert_eq!(body["aps"]["mutable-content"], 1);
	assert_eq!(body["hato"], payload.as_str());

	let (_, deliveries, _) = hato.call("GET", "/api/deliveries", None).await;
	assert_eq!(deliveries["items"][0]["result"], "sent");
	assert_eq!(deliveries["counts"]["sent"], 1);
	let stored = deliveries.to_string();
	assert!(
		!stored.contains(&payload) && !stored.contains(LIVE_TOKEN),
		"no content or token in the web interface"
	);

	let (_, overview, _) = hato.call("GET", "/api/overview", None).await;
	assert_eq!(overview["totals"]["sent"], 1);
	assert_eq!(overview["activeTickets"], 1);
	assert_eq!(overview["days"].as_array().unwrap().len(), 30);
}

#[tokio::test]
async fn refuses_forged_revoked_and_unregistered_tickets() {
	let mut hato = Harness::new().await;
	hato.set_up("correct horse battery").await;
	hato.create_app().await;
	let payload = "Y2lwaGVy";

	let (status, body, _) = hato
		.call("POST", "/v1/push", Some(json!({"ticket": "t1.k1.AAAA", "payload": payload})))
		.await;
	assert_eq!((status, body["error"].as_str()), (StatusCode::UNAUTHORIZED, Some("invalid_ticket")));

	let dead = hato.register(DEAD_TOKEN).await;
	let (status, body, _) = hato
		.call("POST", "/v1/push", Some(json!({"ticket": dead, "payload": payload})))
		.await;
	assert_eq!((status, body["error"].as_str()), (StatusCode::GONE, Some("unregistered")));
	let before = hato.fake.received.lock().unwrap().len();
	let (status, _, _) = hato
		.call("POST", "/v1/push", Some(json!({"ticket": dead, "payload": payload})))
		.await;
	assert_eq!(status, StatusCode::GONE);
	assert_eq!(hato.fake.received.lock().unwrap().len(), before, "Apple isn't asked again");

	let live = hato.register(LIVE_TOKEN).await;
	let (status, _, _) = hato.call("DELETE", "/v1/ticket", Some(json!({"ticket": live}))).await;
	assert_eq!(status, StatusCode::NO_CONTENT);
	let (status, body, _) = hato
		.call("POST", "/v1/push", Some(json!({"ticket": live, "payload": payload})))
		.await;
	assert_eq!((status, body["error"].as_str()), (StatusCode::FORBIDDEN, Some("ticket_revoked")));
}

#[tokio::test]
async fn limits_pushes_per_ticket_and_renewal_revokes_the_old_ticket() {
	let mut hato = Harness::new().await;
	hato.set_up("correct horse battery").await;
	let app = hato.create_app().await;
	let ticket = hato.register(LIVE_TOKEN).await;

	for _ in 0..3 {
		let (status, _, _) = hato
			.call("POST", "/v1/push", Some(json!({"ticket": ticket, "payload": "eA"})))
			.await;
		assert_eq!(status, StatusCode::OK);
	}
	let (status, _, headers) = hato
		.call("POST", "/v1/push", Some(json!({"ticket": ticket, "payload": "eA"})))
		.await;
	assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "the app allows 3 per hour per ticket");
	assert!(headers.contains_key(header::RETRY_AFTER));

	let (status, renewed, _) = hato
		.call(
			"POST",
			"/v1/register",
			Some(json!({"bundleId": "ch.example.turtle", "environment": "sandbox", "deviceToken": LIVE_TOKEN, "previousTicket": ticket})),
		)
		.await;
	assert_eq!(status, StatusCode::CREATED);
	let (status, body, _) = hato
		.call("POST", "/v1/push", Some(json!({"ticket": ticket, "payload": "eA"})))
		.await;
	assert_eq!((status, body["error"].as_str()), (StatusCode::FORBIDDEN, Some("ticket_revoked")));

	let (_, tickets, _) = hato.call("GET", &format!("/api/tickets?app={app}"), None).await;
	let statuses: Vec<&str> = tickets
		.as_array()
		.unwrap()
		.iter()
		.map(|ticket| ticket["status"].as_str().unwrap())
		.collect();
	assert_eq!(statuses.len(), 2);
	assert!(statuses.contains(&"revoked") && statuses.contains(&"active"));
	assert!(renewed["ticket"].as_str().unwrap() != ticket);
}

#[tokio::test]
async fn the_webhook_url_is_sealed_and_never_sent_back() {
	let mut hato = Harness::new().await;
	hato.set_up("correct horse battery").await;
	let save = |url: Option<&str>| {
		let mut body = json!({"alertFormat": "ntfy", "deliveryRetentionDays": 7});
		if let Some(url) = url {
			body["alertWebhookUrl"] = json!(url);
		}
		body
	};
	let stored = |hato: &Harness| {
		let db = hato.state.db.clone();
		async move {
			sqlx::query_scalar::<_, String>("SELECT value FROM setting WHERE key = 'alert_webhook_url'")
				.fetch_optional(&db)
				.await
				.unwrap()
		}
	};

	let (status, _, _) = hato
		.call("PUT", "/api/settings", Some(save(Some("https://ntfy.sh/secret-topic"))))
		.await;
	assert_eq!(status, StatusCode::NO_CONTENT);
	assert!(!stored(&hato).await.unwrap().contains("secret-topic"), "sealed at rest");

	let (_, view, headers) = hato.call("GET", "/api/settings", None).await;
	assert_eq!(headers[header::CACHE_CONTROL], "no-store");
	assert_eq!(
		view["settings"],
		json!({"alertWebhookSet": true, "alertFormat": "ntfy", "deliveryRetentionDays": 7})
	);
	assert!(!view.to_string().contains("secret-topic"));

	// Without a URL the saved one stays; an empty one removes it.
	let (status, _, _) = hato.call("PUT", "/api/settings", Some(save(None))).await;
	assert_eq!(status, StatusCode::NO_CONTENT);
	let settings = hato::settings::Settings::load(&hato.state.db).await.unwrap();
	assert_eq!(
		settings.webhook_url(&hato.state.config.data_key).as_deref(),
		Some("https://ntfy.sh/secret-topic")
	);
	hato.call("PUT", "/api/settings", Some(save(Some("")))).await;
	assert_eq!(stored(&hato).await, None);

	let (status, _, _) = hato.call("PUT", "/api/settings", Some(save(Some("ftp://nope")))).await;
	assert_eq!(status, StatusCode::BAD_REQUEST);
}
