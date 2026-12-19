//! A toy OpenID Connect provider for tests and local development. Never expose it:
//! it signs in anyone as whoever they say they are.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use axum::{
    Form, Json, Router,
    extract::{Query, State},
    response::{Html, Redirect},
    routing::{get, post},
};
use base64::{Engine as _, prelude::BASE64_URL_SAFE_NO_PAD as BASE64};
use rsa::sha2::{Digest, Sha256};
use rsa::{
    RsaPrivateKey,
    pkcs1v15::SigningKey,
    signature::{SignatureEncoding, Signer},
    traits::PublicKeyParts,
};
use serde_json::{Value, json};

type Params = HashMap<String, String>;

struct Idp {
    issuer: String,
    key: RsaPrivateKey,
    /// What was asked for and who answered, by code.
    codes: Mutex<HashMap<String, Params>>,
}

pub async fn serve(listener: tokio::net::TcpListener) {
    let issuer = format!("http://{}", listener.local_addr().unwrap());
    let key = RsaPrivateKey::new(&mut rsa::rand_core::OsRng, 2048).unwrap();
    let idp = Arc::new(Idp {
        issuer,
        key,
        codes: Mutex::default(),
    });
    let app = Router::new()
        .route("/.well-known/openid-configuration", get(discovery))
        .route("/jwks", get(jwks))
        .route("/authorize", get(form))
        .route("/approve", get(approve))
        .route("/token", post(token))
        .with_state(idp);
    axum::serve(listener, app).await.unwrap();
}

async fn discovery(State(idp): State<Arc<Idp>>) -> Json<Value> {
    let issuer = &idp.issuer;
    Json(json!({
        "issuer": issuer,
        "authorization_endpoint": format!("{issuer}/authorize"),
        "token_endpoint": format!("{issuer}/token"),
        "jwks_uri": format!("{issuer}/jwks"),
        "response_types_supported": ["code"],
        "subject_types_supported": ["public"],
        "id_token_signing_alg_values_supported": ["RS256"],
    }))
}

async fn jwks(State(idp): State<Arc<Idp>>) -> Json<Value> {
    let encode = |n: &rsa::BigUint| BASE64.encode(n.to_bytes_be());
    Json(json!({ "keys": [{
        "kty": "RSA", "use": "sig", "alg": "RS256", "kid": "test",
        "n": encode(idp.key.n()), "e": encode(idp.key.e()),
    }] }))
}

async fn form(Query(params): Query<Params>) -> Html<String> {
    let escape = |s: &str| {
        s.replace('&', "&amp;")
            .replace('"', "&quot;")
            .replace('<', "&lt;")
    };
    let hidden: String = params
        .iter()
        .map(|(k, v)| {
            format!(
                "<input type=hidden name=\"{}\" value=\"{}\">",
                escape(k),
                escape(v)
            )
        })
        .collect();
    Html(format!(
        "<h1>Test provider</h1><form action=/approve>{hidden}<input name=email value=anna@example.com> \
         <input name=name value=Anna> <button>Sign in</button></form>"
    ))
}

async fn approve(State(idp): State<Arc<Idp>>, Query(params): Query<Params>) -> Redirect {
    let code = format!("code{}", idp.codes.lock().unwrap().len());
    let url = format!("{}?code={code}&state={}", params["redirect_uri"], params["state"]);
    idp.codes.lock().unwrap().insert(code, params);
    Redirect::to(&url)
}

async fn token(State(idp): State<Arc<Idp>>, Form(form): Form<Params>) -> Result<Json<Value>, Json<Value>> {
    let refuse = || Json(json!({ "error": "invalid_grant" }));
    let asked = idp
        .codes
        .lock()
        .unwrap()
        .remove(&form["code"])
        .ok_or_else(refuse)?;
    if BASE64.encode(Sha256::digest(&form["code_verifier"])) != asked["code_challenge"] {
        return Err(refuse());
    }
    let now = recall_storage::now_ms() / 1000;
    let claims = json!({
        "iss": idp.issuer, "aud": asked["client_id"], "sub": asked["email"],
        "iat": now, "exp": now + 300, "nonce": asked["nonce"],
        "email": asked["email"], "name": asked["name"],
        "email_verified": !asked.contains_key("unverified"),
    });
    let part = |value: Value| BASE64.encode(value.to_string());
    let signed = format!(
        "{}.{}",
        part(json!({ "alg": "RS256", "kid": "test" })),
        part(claims)
    );
    let signature = SigningKey::<Sha256>::new(idp.key.clone())
        .sign(signed.as_bytes())
        .to_vec();
    Ok(Json(json!({
        "access_token": "unused", "token_type": "Bearer",
        "id_token": format!("{signed}.{}", BASE64.encode(signature)),
    })))
}
