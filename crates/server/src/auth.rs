//! Sign-in through any OpenID Connect provider, accounts, roles and invites.

use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use axum::{
    Router,
    extract::{FromRequestParts, Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header, request::Parts},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use base64::{Engine as _, prelude::BASE64_URL_SAFE_NO_PAD as BASE64};
use hmac::{Hmac, KeyInit, Mac};
use openidconnect::{
    AuthorizationCode, ClientId, ClientSecret, CsrfToken, IssuerUrl, Nonce, OAuth2TokenResponse,
    PkceCodeChallenge, PkceCodeVerifier, RedirectUrl, Scope, TokenResponse,
    core::{CoreAuthenticationFlow, CoreClient, CoreProviderMetadata, CoreUserInfoClaims},
    reqwest,
};
use recall_storage::{
    journal::{Action, Entry, Source, Who},
    now_ms,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};

use crate::{
    App, RIGHTS_CACHE, Shared,
    error::{ApiError, FORBIDDEN, UNAUTHORIZED},
    random_token,
    settings::{Auth, Role, Signup},
};

const SESSION: Duration = Duration::from_secs(30 * 24 * 3600);
const LOGIN: Duration = Duration::from_secs(10 * 60);
pub const INVITE_DAYS: u64 = 7;
const DAY_MS: u64 = 24 * 3600 * 1000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct User {
    pub id: String,
    pub name: String,
    pub email: String,
    pub role: Role,
    pub disabled: bool,
    pub created_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Invite {
    pub role: Role,
    /// If set, only the owner of this verified address can use it.
    pub email: Option<String>,
    pub expires_ms: u64,
    pub created_by: String,
    /// Works only while there is no administrator.
    #[serde(default)]
    pub setup: bool,
}

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/login", get(login))
        .route("/callback", get(callback))
        .route("/logout", post(logout))
}

/// A signed-in person; rejects the request if there is none.
impl FromRequestParts<Shared> for User {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, app: &Shared) -> Result<Self, ApiError> {
        if matches!(app.settings.auth, Auth::None) {
            return Ok(User {
                id: "local".into(),
                name: String::new(),
                email: String::new(),
                role: Role::Admin,
                disabled: false,
                created_ms: 0,
            });
        }
        let cookie = cookie(&parts.headers, app.session_cookie()).ok_or(UNAUTHORIZED)?;
        let session: Session = app.verify("session", cookie).ok_or(UNAUTHORIZED)?;
        let user = app.user(&session.user).await?.ok_or(UNAUTHORIZED)?;
        if user.disabled {
            Err(UNAUTHORIZED)
        } else {
            Ok(user)
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Session {
    user: String,
}

/// What must survive the trip to the provider and back.
#[derive(Serialize, Deserialize)]
struct Login {
    state: String,
    nonce: String,
    verifier: String,
    invite: Option<String>,
    next: String,
}

#[derive(Serialize, Deserialize)]
struct Signed<T> {
    purpose: String,
    expires_ms: u64,
    data: T,
}

impl App {
    fn session_cookie(&self) -> &'static str {
        // The prefix makes browsers refuse a cookie set by a neighboring subdomain.
        if self.settings.is_https() {
            "__Host-recall"
        } else {
            "recall"
        }
    }

    fn mac(&self, data: &[u8]) -> Hmac<Sha256> {
        let mut mac = Hmac::<Sha256>::new_from_slice(&self.key).expect("any key length works");
        mac.update(data);
        mac
    }

    fn sign<T: Serialize>(&self, purpose: &str, data: T, lifetime: Duration) -> Result<String> {
        let expires_ms = now_ms() + lifetime.as_millis() as u64;
        let json = serde_json::to_vec(&Signed {
            purpose: purpose.into(),
            expires_ms,
            data,
        })?;
        let mac = self.mac(&json).finalize().into_bytes();
        Ok(format!("{}.{}", BASE64.encode(json), BASE64.encode(mac)))
    }

    fn verify<T: DeserializeOwned>(&self, purpose: &str, token: &str) -> Option<T> {
        let (json, mac) = token.split_once('.')?;
        let (json, mac) = (BASE64.decode(json).ok()?, BASE64.decode(mac).ok()?);
        self.mac(&json).verify_slice(&mac).ok()?;
        let signed: Signed<T> = serde_json::from_slice(&json).ok()?;
        (signed.purpose == purpose && signed.expires_ms > now_ms()).then_some(signed.data)
    }

    fn set_cookie(&self, name: &str, value: &str, lifetime: Duration) -> Result<HeaderValue> {
        let secure = if self.settings.is_https() { "; Secure" } else { "" };
        let age = lifetime.as_secs();
        Ok(HeaderValue::from_str(&format!(
            "{name}={value}; Path=/; HttpOnly; SameSite=Lax; Max-Age={age}{secure}"
        ))?)
    }

    async fn user(&self, id: &str) -> Result<Option<User>> {
        if let Some((at, user)) = self.users.lock().expect("no panics under this lock").get(id)
            && at.elapsed() < RIGHTS_CACHE
        {
            return Ok(Some(user.clone()));
        }
        let user: Option<User> = self.system.get("users", id).await?;
        if let Some(user) = &user {
            self.remember(user);
        }
        Ok(user)
    }

    fn remember(&self, user: &User) {
        let mut users = self.users.lock().expect("no panics under this lock");
        users.insert(user.id.clone(), (Instant::now(), user.clone()));
    }

    pub async fn save_user(&self, user: &User) -> Result<()> {
        self.system.put("users", &user.id, user).await?;
        self.remember(user);
        Ok(())
    }
}

fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .find_map(|pair| pair.trim().strip_prefix(name)?.strip_prefix('='))
}

pub async fn has_admin(app: &App) -> Result<bool> {
    let users: Vec<(String, User)> = app.system.list("users").await?;
    Ok(users
        .iter()
        .any(|(_, user)| user.role == Role::Admin && !user.disabled))
}

pub async fn create_setup_invite(app: &App) -> Result<String> {
    let code = random_token::<16>();
    let invite = Invite {
        role: Role::Admin,
        email: None,
        expires_ms: now_ms() + INVITE_DAYS * DAY_MS,
        created_by: "setup".into(),
        setup: true,
    };
    app.system.put("invites", &code, &invite).await?;
    Ok(code)
}

#[derive(Deserialize)]
struct LoginQuery {
    invite: Option<String>,
    next: Option<String>,
}

type Provider = (CoreProviderMetadata, reqwest::Client);

/// Read anew for every sign-in, so a key change at the provider needs no restart.
async fn provider(issuer: &str) -> Result<Provider> {
    let http = reqwest::ClientBuilder::new()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(15))
        .build()?;
    let metadata = CoreProviderMetadata::discover_async(IssuerUrl::new(issuer.into())?, &http)
        .await
        .context("cannot read the settings of the OIDC provider")?;
    Ok((metadata, http))
}

macro_rules! client {
    ($app:expr, $metadata:expr, $id:expr, $secret:expr) => {
        CoreClient::from_provider_metadata(
            $metadata,
            ClientId::new($id.clone()),
            $secret.clone().map(ClientSecret::new),
        )
        .set_redirect_uri(
            RedirectUrl::new(format!("{}/auth/callback", $app.settings.origin)).context("bad RECALL_URL")?,
        )
    };
}

async fn login(State(app): State<Shared>, Query(query): Query<LoginQuery>) -> Result<Response, ApiError> {
    let Auth::Oidc {
        issuer,
        client_id,
        client_secret,
    } = &app.settings.auth
    else {
        return Ok(Redirect::to("/").into_response());
    };
    let (metadata, _) = provider(issuer).await?;
    let client = client!(app, metadata, client_id, client_secret);
    let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
    let (url, state, nonce) = client
        .authorize_url(
            CoreAuthenticationFlow::AuthorizationCode,
            CsrfToken::new_random,
            Nonce::new_random,
        )
        .add_scope(Scope::new("email".into()))
        .add_scope(Scope::new("profile".into()))
        .set_pkce_challenge(challenge)
        .url();
    let login = Login {
        state: state.secret().clone(),
        nonce: nonce.secret().clone(),
        verifier: verifier.secret().clone(),
        invite: query.invite,
        next: query
            .next
            .filter(|next| is_local(next))
            .unwrap_or_else(|| "/".into()),
    };
    let cookie = app.set_cookie("recall_login", &app.sign("login", login, LOGIN)?, LOGIN)?;
    Ok(([(header::SET_COOKIE, cookie)], Redirect::to(url.as_str())).into_response())
}

/// Only a path on this site, so that a login link cannot lead elsewhere.
fn is_local(next: &str) -> bool {
    next.starts_with('/')
        && !next.starts_with("//")
        && !next.contains('\\')
        && !next.contains(char::is_control)
}

#[derive(Deserialize)]
struct CallbackQuery {
    code: Option<String>,
    state: Option<String>,
}

async fn callback(
    State(app): State<Shared>,
    Query(query): Query<CallbackQuery>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    // People see this address, so problems lead to a page that explains them.
    let failed = |reason: &str| Redirect::to(&format!("/?problem={reason}")).into_response();
    let login: Option<Login> = cookie(&headers, "recall_login").and_then(|c| app.verify("login", c));
    let (Some(login), Some(code), Some(state)) = (login, query.code, query.state) else {
        return Ok(failed("login_expired"));
    };
    if login.state != state {
        return Ok(failed("login_expired"));
    }
    let identity = match identify(&app, code, &login).await {
        Ok(identity) => identity,
        Err(e) => {
            tracing::warn!("sign-in failed: {e:#}");
            return Ok(failed("login_failed"));
        }
    };
    let user = match admit(&app, identity, login.invite.as_deref()).await? {
        Ok(user) => user,
        Err(reason) => return Ok(failed(reason)),
    };

    let session = app.sign("session", Session { user: user.id }, SESSION)?;
    let mut response = Redirect::to(&login.next).into_response();
    let cookies = response.headers_mut();
    cookies.append(
        header::SET_COOKIE,
        app.set_cookie(app.session_cookie(), &session, SESSION)?,
    );
    cookies.append(
        header::SET_COOKIE,
        app.set_cookie("recall_login", "", Duration::ZERO)?,
    );
    Ok(response)
}

struct Identity {
    id: String,
    name: String,
    email: String,
    email_verified: bool,
}

async fn identify(app: &App, code: String, login: &Login) -> Result<Identity> {
    let Auth::Oidc {
        issuer,
        client_id,
        client_secret,
    } = &app.settings.auth
    else {
        anyhow::bail!("sign-in is turned off");
    };
    let (metadata, http) = provider(issuer).await?;
    let has_user_info = metadata.userinfo_endpoint().is_some();
    let client = client!(app, metadata, client_id, client_secret);
    let tokens = client
        .exchange_code(AuthorizationCode::new(code))?
        .set_pkce_verifier(PkceCodeVerifier::new(login.verifier.clone()))
        .request_async(&http)
        .await
        .context("the provider refused the code")?;
    let id_token = tokens.id_token().context("the provider sent no ID token")?;
    let claims = id_token.claims(&client.id_token_verifier(), &Nonce::new(login.nonce.clone()))?;

    let mut email = claims.email().map(|e| e.to_string());
    let mut email_verified = claims.email_verified().unwrap_or(false);
    let mut name = claims.name().and_then(|n| n.get(None)).map(|n| n.to_string());
    if has_user_info && (email.is_none() || name.is_none()) {
        let info: CoreUserInfoClaims = client
            .user_info(tokens.access_token().clone(), Some(claims.subject().clone()))?
            .request_async(&http)
            .await
            .context("cannot read the profile")?;
        if email.is_none() {
            email = info.email().map(|e| e.to_string());
            email_verified = info.email_verified().unwrap_or(false);
        }
        name = name.or_else(|| info.name().and_then(|n| n.get(None)).map(|n| n.to_string()));
    }
    let email = email.unwrap_or_default().to_lowercase();
    Ok(Identity {
        id: hex(&Sha256::digest(format!(
            "{issuer}\n{}",
            claims.subject().as_str()
        )))[..32]
            .to_owned(),
        name: name
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| email.clone()),
        email,
        email_verified,
    })
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Finds or creates the account; the inner error is a reason to show.
async fn admit(app: &App, identity: Identity, code: Option<&str>) -> Result<Result<User, &'static str>> {
    let known: Option<User> = app.system.get("users", &identity.id).await?;
    if known.as_ref().is_some_and(|user| user.disabled) {
        return Ok(Err("disabled"));
    }
    let invited = match code {
        Some(code) => redeem(app, code, &identity, known.as_ref()).await?,
        None => None,
    };
    let role = match (&known, invited) {
        (Some(user), invited) => user.role.max(invited.unwrap_or(user.role)),
        (None, Some(role)) => role,
        (None, None) if code.is_some() => return Ok(Err("bad_invite")),
        (None, None) if self_signup(&app.settings.signup, &identity) => app.settings.signup_role,
        (None, None) => return Ok(Err("invite_needed")),
    };
    let is_new = known.is_none();
    let user = User {
        id: identity.id,
        name: identity.name,
        email: identity.email,
        role,
        disabled: false,
        created_ms: known.map_or_else(now_ms, |user| user.created_ms),
    };
    app.save_user(&user).await?;
    if is_new {
        let who = Who {
            source: Source::User,
            name: user.name.clone(),
        };
        let entry = Entry {
            who,
            action: Action::Joined,
            project: None,
            page: None,
            subject: user.email.clone(),
            detail: Some(user.role.name().into()),
        };
        app.record(entry).await;
    }
    Ok(Ok(user))
}

fn self_signup(signup: &Signup, identity: &Identity) -> bool {
    match signup {
        Signup::Invite => false,
        Signup::Open => true,
        Signup::Domains(domains) => {
            let domain = identity.email.rsplit_once('@').map_or("", |(_, domain)| domain);
            identity.email_verified && domains.iter().any(|d| d == domain)
        }
    }
}

/// Uses the invite up and returns its role, or `None` if it does not fit.
async fn redeem(app: &App, code: &str, identity: &Identity, known: Option<&User>) -> Result<Option<Role>> {
    let Some(invite) = app.system.get::<Invite>("invites", code).await? else {
        return Ok(None);
    };
    let fits = match &invite.email {
        Some(email) => identity.email_verified && *email == identity.email,
        None => true,
    };
    if !fits || invite.expires_ms < now_ms() || (invite.setup && has_admin(app).await?) {
        return Ok(None);
    }
    // Someone who already has this role opened the link by mistake: leave it for others.
    if known.is_some_and(|user| user.role >= invite.role) {
        return Ok(None);
    }
    if !app.system.create("invites-used", code, &identity.id).await? {
        // The same person may retry if something failed after this point.
        let by: Option<String> = app.system.get("invites-used", code).await?;
        if by.as_deref() != Some(&identity.id) || known.is_some() {
            return Ok(None);
        }
    }
    Ok(Some(invite.role))
}

async fn logout(State(app): State<Shared>) -> Result<Response, ApiError> {
    let cookie = app.set_cookie(app.session_cookie(), "", Duration::ZERO)?;
    Ok((StatusCode::NO_CONTENT, [(header::SET_COOKIE, cookie)]).into_response())
}

pub fn require(user: &User, role: Role) -> Result<(), ApiError> {
    if user.role >= role { Ok(()) } else { Err(FORBIDDEN) }
}

pub fn new_invite(by: &User, role: Role, email: Option<String>) -> Result<Invite> {
    let email = email.map(|e| e.trim().to_lowercase()).filter(|e| !e.is_empty());
    ensure!(email.as_ref().is_none_or(|e| e.contains('@')), "not an email");
    Ok(Invite {
        role,
        email,
        expires_ms: now_ms() + INVITE_DAYS * DAY_MS,
        created_by: by.id.clone(),
        setup: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_stays_on_this_site() {
        assert!(is_local("/p/abc?x=1"));
        for bad in [
            "",
            "https://evil.com",
            "//evil.com",
            "/\\evil.com",
            "/\nx",
            "javascript:1",
        ] {
            assert!(!is_local(bad), "{bad:?}");
        }
    }
}
