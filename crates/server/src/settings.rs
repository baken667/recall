use std::{net::SocketAddr, path::PathBuf};

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Viewer,
    Editor,
    Admin,
}

impl Role {
    pub fn name(self) -> &'static str {
        match self {
            Self::Viewer => "viewer",
            Self::Editor => "editor",
            Self::Admin => "admin",
        }
    }
}

/// Who may get an account without an invite.
#[derive(Debug, Clone, PartialEq)]
pub enum Signup {
    Invite,
    Open,
    /// Verified addresses in these domains.
    Domains(Vec<String>),
}

#[derive(Debug, Clone)]
pub enum Auth {
    /// For one person on their own computer.
    None,
    Oidc {
        issuer: String,
        client_id: String,
        client_secret: Option<String>,
    },
}

#[derive(Debug, Clone)]
pub struct Settings {
    /// Address people open, without a path: `https://recall.example.com`.
    pub origin: String,
    pub listen: SocketAddr,
    pub auth: Auth,
    pub signup: Signup,
    pub signup_role: Role,
    /// Built web interface.
    pub web: PathBuf,
    pub about: About,
}

/// What the owner of the server tells its users. Shown on the About page.
#[derive(Debug, Clone, Default, Serialize)]
pub struct About {
    /// The AGPL asks to offer the source code of a changed version.
    pub source: Option<String>,
    pub privacy: Option<String>,
    pub terms: Option<String>,
}

impl Settings {
    pub fn from_env() -> Result<Self> {
        Self::parse(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))
    }

    pub fn parse(var: impl Fn(&str) -> Option<String>) -> Result<Self> {
        let listen: SocketAddr = var("RECALL_LISTEN")
            .unwrap_or_else(|| "127.0.0.1:3000".into())
            .parse()
            .context("RECALL_LISTEN must look like 127.0.0.1:3000")?;
        let url = var("RECALL_URL")
            // Render tells each service its own address.
            .or_else(|| var("RENDER_EXTERNAL_URL"))
            .unwrap_or_else(|| format!("http://localhost:{}", listen.port()));
        let url = url::Url::parse(&url).context("RECALL_URL is not a URL")?;
        ensure!(
            matches!(url.scheme(), "http" | "https") && url.path() == "/" && url.query().is_none(),
            "RECALL_URL must be an address without a path"
        );

        let auth = match (var("RECALL_AUTH").as_deref(), var("OIDC_ISSUER")) {
            (Some("none"), _) => {
                ensure!(
                    listen.ip().is_loopback(),
                    "RECALL_AUTH=none works only on a loopback address"
                );
                Auth::None
            }
            (Some(other), _) => bail!("RECALL_AUTH={other} is unknown, the only value is none"),
            (None, Some(issuer)) => Auth::Oidc {
                issuer,
                client_id: var("OIDC_CLIENT_ID").context("set OIDC_CLIENT_ID")?,
                client_secret: var("OIDC_CLIENT_SECRET"),
            },
            (None, None) => {
                bail!("set OIDC_ISSUER, or RECALL_AUTH=none to use Recall alone on this computer")
            }
        };
        let signup = match var("RECALL_SIGNUP").as_deref() {
            None | Some("invite") => Signup::Invite,
            Some("open") => Signup::Open,
            Some(list) if list.starts_with("domain:") => {
                let domains: Vec<_> = list["domain:".len()..]
                    .split(',')
                    .map(|d| d.trim().to_lowercase())
                    .collect();
                ensure!(
                    domains.iter().all(|d| d.contains('.')),
                    "RECALL_SIGNUP: {list} has a bad domain"
                );
                Signup::Domains(domains)
            }
            Some(other) => bail!("RECALL_SIGNUP={other} is unknown: use invite, open or domain:example.com"),
        };
        let signup_role = match var("RECALL_SIGNUP_ROLE").as_deref() {
            None | Some("viewer") => Role::Viewer,
            Some("editor") => Role::Editor,
            Some(other) => bail!("RECALL_SIGNUP_ROLE={other} is unknown: use viewer or editor"),
        };
        let link = |name: &str| -> Result<Option<String>> {
            let Some(link) = var(name) else { return Ok(None) };
            let url = url::Url::parse(&link).with_context(|| format!("{name} is not a URL"))?;
            ensure!(
                matches!(url.scheme(), "http" | "https"),
                "{name} must start with https://"
            );
            Ok(Some(link))
        };
        Ok(Self {
            about: About {
                source: link("RECALL_SOURCE_URL")?,
                privacy: link("RECALL_PRIVACY_URL")?,
                terms: link("RECALL_TERMS_URL")?,
            },
            origin: url.origin().ascii_serialization(),
            listen,
            auth,
            signup,
            signup_role,
            web: var("RECALL_WEB").map_or_else(web_folder, PathBuf::from),
        })
    }

    pub fn is_https(&self) -> bool {
        self.origin.starts_with("https://")
    }
}

/// Archives of a release keep `web` next to the program. In the source it is where the build puts it.
fn web_folder() -> PathBuf {
    std::env::current_exe()
        // The program may be started through a link.
        .and_then(|exe| exe.canonicalize())
        .ok()
        .and_then(|exe| Some(exe.parent()?.join("web")))
        .filter(|web| web.is_dir())
        .unwrap_or_else(|| "apps/web/dist".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(vars: &[(&str, &str)]) -> Result<Settings> {
        Settings::parse(|name| vars.iter().find(|(n, _)| *n == name).map(|(_, v)| v.to_string()))
    }

    #[test]
    fn takes_the_address_from_render() {
        let render = ("RENDER_EXTERNAL_URL", "https://recall-ab12.onrender.com");
        let oidc = [
            ("OIDC_ISSUER", "https://id.example.com"),
            ("OIDC_CLIENT_ID", "x"),
            render,
        ];
        assert_eq!(parse(&oidc).unwrap().origin, render.1);
        let own = [&oidc[..], &[("RECALL_URL", "https://recall.example.com")]].concat();
        assert_eq!(parse(&own).unwrap().origin, "https://recall.example.com");
    }

    #[test]
    fn never_open_by_accident() {
        assert!(parse(&[]).is_err());
        assert!(parse(&[("RECALL_AUTH", "none"), ("RECALL_LISTEN", "0.0.0.0:3000")]).is_err());
        assert!(parse(&[("RECALL_AUTH", "off")]).is_err());
        let oidc = [("OIDC_ISSUER", "https://id.example.com"), ("OIDC_CLIENT_ID", "x")];
        assert_eq!(parse(&oidc).unwrap().signup, Signup::Invite);
        assert!(parse(&[oidc[0], oidc[1], ("RECALL_SIGNUP", "opne")]).is_err());
        assert!(parse(&[oidc[0], oidc[1], ("RECALL_TERMS_URL", "javascript:alert(1)")]).is_err());
        assert!(parse(&[oidc[0], oidc[1], ("RECALL_URL", "https://a.com/wiki")]).is_err());
    }
}
