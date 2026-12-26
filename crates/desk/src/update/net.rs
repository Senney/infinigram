//! The only way out to the network, kept behind a trait so that tests use a local server.

use rustls::crypto::ring;
use std::error::Error;
use std::fmt;
use std::io::Read;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;
use ureq::http::uri::InvalidUri;
use ureq::http::{Response, Uri};
use ureq::{Agent, Body, Proxy};

use ureq::tls::{RootCerts, TlsConfig};

/// A download that gets nothing for this long is given up.
const STALLED: Duration = Duration::from_secs(60);
const LIST_TIMEOUT: Duration = Duration::from_secs(30);
const LIST_LIMIT: u64 = 32 << 20;
const REDIRECTS: usize = 10;

/// Why the release list or a file was not fetched. The text is for a log.
#[derive(Debug)]
pub enum NetError {
    /// The address is not one the updater may go to.
    Refused(String),
    /// A redirect that does not say where to.
    NoPlace,
    /// A redirect to, or from, something that is not an address.
    BadAddress(Option<InvalidUri>),
    /// One redirect after another.
    TooManyRedirects,
    /// The release list was answered with this status.
    Answered(u16),
    /// A file was answered with this status.
    Download(u16),
    /// The request or its answer failed on the way.
    Request(Box<ureq::Error>),
    /// What another [`Net`] has to say.
    Other(Box<dyn Error + Send + Sync>),
}

impl fmt::Display for NetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(url) => write!(f, "Refused to go to {url}."),
            Self::NoPlace => f.write_str("A redirect without a place to go."),
            Self::BadAddress(_) => f.write_str("A bad address."),
            Self::TooManyRedirects => f.write_str("Too many redirects."),
            Self::Answered(status) => write!(f, "GitHub answered {status}."),
            Self::Download(status) => write!(f, "The download failed ({status})."),
            Self::Request(error) => error.fmt(f),
            Self::Other(error) => error.fmt(f),
        }
    }
}

impl Error for NetError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::BadAddress(error) => error.as_ref().map(|error| error as _),
            // Their text is this one's.
            Self::Request(error) => error.source(),
            Self::Other(error) => error.source(),
            _ => None,
        }
    }
}

impl From<ureq::Error> for NetError {
    fn from(error: ureq::Error) -> Self {
        Self::Request(Box::new(error))
    }
}

/// What the updater asks of the outside world.
pub trait Net: Send + Sync {
    /// The text of one page of the release list.
    ///
    /// # Errors
    ///
    /// If the address is not allowed, cannot be reached or does not answer with the list.
    fn list(&self, url: &str) -> Result<String, NetError>;
    /// The bytes of a release file. Reading fails when the download stalls.
    ///
    /// # Errors
    ///
    /// If the address is not allowed, cannot be reached or does not answer with the file.
    fn file(&self, url: &str) -> Result<Box<dyn Read>, NetError>;
}

/// GitHub and the servers it sends downloads on to, over HTTPS, and `test` (an origin ending in "/") if given.
#[must_use]
pub fn allowed(url: &str, test: Option<&str>) -> bool {
    if test.is_some_and(|origin| url.starts_with(origin)) {
        return true;
    }
    let Ok(uri) = url.parse::<Uri>() else {
        return false;
    };
    uri.scheme_str() == Some("https")
        && uri.host().is_some_and(|host| {
            host == "github.com"
                || host == "api.github.com"
                || host.ends_with(".githubusercontent.com")
        })
}

/// The HTTPS proxy that `scutil --proxy` reports, as Mac settings have it. Automatic (PAC) setups are not read.
#[must_use]
pub fn mac_proxy(scutil: &str) -> Option<String> {
    let value = |key: &str| {
        scutil.lines().find_map(|line| {
            let (name, value) = line.split_once(" : ")?;
            (name.trim() == key).then(|| value.trim().to_string())
        })
    };
    if value("HTTPSEnable")? != "1" {
        return None;
    }
    Some(format!(
        "http://{}:{}",
        value("HTTPSProxy")?,
        value("HTTPSPort")?
    ))
}

/// The real client: blocking, with the system's certificates and proxy.
#[derive(Debug)]
pub struct Http {
    agent: Agent,
    test: Option<String>,
}

impl Http {
    /// `test` is the one other origin that may be asked, such as "<http://127.0.0.1:1234>/".
    #[must_use]
    pub fn new(test: Option<String>) -> Self {
        Self::with_stall(test, STALLED)
    }

    /// As [`Http::new`], with another patience for silent servers.
    #[must_use]
    pub fn with_stall(test: Option<String>, stalled: Duration) -> Self {
        // Marked old for lacking post-quantum keys, which GitHub does not ask for. It builds everywhere without the
        // extra tools that the other one needs.
        #[expect(
            deprecated,
            reason = "the other provider needs extra build tools, see above"
        )]
        let provider = ring::default_provider();
        let tls = TlsConfig::builder()
            .root_certs(RootCerts::PlatformVerifier)
            .unversioned_rustls_crypto_provider(Arc::new(provider))
            .build();
        let mut config = Agent::config_builder()
            .tls_config(tls)
            // Redirects are followed by hand, to check where they lead.
            .max_redirects(0)
            .max_redirects_will_error(false)
            .http_status_as_error(false)
            .user_agent("Infinigram")
            .timeout_connect(Some(LIST_TIMEOUT))
            .timeout_recv_response(Some(stalled))
            .timeout_per_read(Some(stalled));
        if test.is_some() {
            // A server on this computer is not behind the proxy.
            config = config.proxy(None);
        } else if let Some(proxy) = system_proxy() {
            config = config.proxy(Some(proxy));
        }
        Self {
            agent: config.build().into(),
            test,
        }
    }

    fn get(
        &self,
        url: &str,
        accept: Option<&str>,
        total: Option<Duration>,
    ) -> Result<Response<Body>, NetError> {
        let mut url = url.to_string();
        for _ in 0..=REDIRECTS {
            if !allowed(&url, self.test.as_deref()) {
                return Err(NetError::Refused(url));
            }
            let mut request = self.agent.get(&url);
            if let Some(accept) = accept {
                request = request.header("accept", accept);
            }
            let request = request.config().timeout_global(total).build();
            let response = request.call()?;
            if !response.status().is_redirection() {
                return Ok(response);
            }
            let to = response
                .headers()
                .get("location")
                .and_then(|value| value.to_str().ok())
                .ok_or(NetError::NoPlace)?;
            url = if to.starts_with('/') && !to.starts_with("//") {
                let uri: Uri = url
                    .parse()
                    .map_err(|error| NetError::BadAddress(Some(error)))?;
                match (uri.scheme_str(), uri.authority()) {
                    (Some(scheme), Some(authority)) => format!("{scheme}://{authority}{to}"),
                    _ => return Err(NetError::BadAddress(None)),
                }
            } else {
                to.to_string()
            };
        }
        Err(NetError::TooManyRedirects)
    }
}

/// Environment variables and, on Windows, the registry are read by the client itself. A Mac has its own settings.
fn system_proxy() -> Option<Proxy> {
    if !cfg!(target_os = "macos") || Proxy::try_from_env().is_some() {
        return None;
    }
    let out = Command::new("/usr/sbin/scutil")
        .arg("--proxy")
        .output()
        .ok()?;
    Proxy::new(&mac_proxy(&String::from_utf8_lossy(&out.stdout))?).ok()
}

impl Net for Http {
    fn list(&self, url: &str) -> Result<String, NetError> {
        let mut response =
            self.get(url, Some("application/vnd.github+json"), Some(LIST_TIMEOUT))?;
        if !response.status().is_success() {
            return Err(NetError::Answered(response.status().as_u16()));
        }
        let list = response
            .body_mut()
            .with_config()
            .limit(LIST_LIMIT)
            .read_to_string()?;
        Ok(list)
    }

    fn file(&self, url: &str) -> Result<Box<dyn Read>, NetError> {
        let response = self.get(url, None, None)?;
        if !response.status().is_success() {
            return Err(NetError::Download(response.status().as_u16()));
        }
        Ok(Box::new(response.into_body().into_reader()))
    }
}
