//! Checks and headers for every request.

use axum::{
    extract::{Request, State},
    http::{HeaderName, HeaderValue, Method, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};

use crate::{Shared, error::ApiError, settings::Auth};

const HEADERS: [(HeaderName, &str); 4] = [
    (
        header::CONTENT_SECURITY_POLICY,
        "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; \
         img-src 'self' https: data:; font-src 'self'; connect-src 'self'; manifest-src 'self'; \
         base-uri 'none'; form-action 'self'; frame-ancestors 'none'",
    ),
    (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    // Addresses of shared pages are secret.
    (header::REFERRER_POLICY, "no-referrer"),
    (header::X_FRAME_OPTIONS, "DENY"),
];

pub async fn protect(State(app): State<Shared>, request: Request, next: Next) -> Response {
    if let Err(refusal) = check(&app, &request) {
        return refusal.into_response();
    }
    let mut response = next.run(request).await;
    for (name, value) in HEADERS {
        response
            .headers_mut()
            .entry(name)
            .or_insert(HeaderValue::from_static(value));
    }
    response
}

fn check(app: &Shared, request: &Request) -> Result<(), ApiError> {
    let origin = app.settings.origin.as_str();
    let value = |name| {
        request
            .headers()
            .get(name)
            .and_then(|v: &HeaderValue| v.to_str().ok())
    };

    // Other sites must not act on behalf of a signed-in person. Browsers always send Origin here.
    let safe = matches!(*request.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    if !safe && value(header::ORIGIN) != Some(origin) {
        return Err(ApiError(StatusCode::FORBIDDEN, "wrong_origin"));
    }
    // Without sign-in the only protection is the address itself: a foreign name
    // that resolves to this computer must not work.
    if matches!(app.settings.auth, Auth::None) {
        let host = origin.split_once("://").map(|(_, host)| host);
        if value(header::HOST) != host {
            return Err(ApiError(StatusCode::MISDIRECTED_REQUEST, "wrong_host"));
        }
    }
    Ok(())
}

pub async fn cache_assets(mut response: Response) -> Response {
    if response.status() == StatusCode::OK {
        let value = HeaderValue::from_static("public, max-age=31536000, immutable");
        response.headers_mut().insert(header::CACHE_CONTROL, value);
    }
    response
}
