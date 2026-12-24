//! The small part of HTTP the watcher needs: GET, a few headers, and redirects that are followed
//! only to hosts the caller names.

use std::io::Read;
use std::time::Duration;

use url::Url;

const MAX_REDIRECTS: usize = 5;

#[derive(Clone, Debug)]
pub struct Request {
    pub url: Url,
    pub headers: Vec<(&'static str, String)>,
    /// Longest wait for the server at any one step.
    pub timeout: Duration,
    /// Longest time for the whole exchange, when it is bounded.
    pub deadline: Option<Duration>,
}

pub struct Response {
    pub status: u16,
    pub etag: Option<String>,
    pub location: Option<String>,
    pub rate_limit_remaining: Option<String>,
    /// A timeout while reading is `io::ErrorKind::TimedOut`.
    pub body: Box<dyn Read>,
}

impl Response {
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }

    pub fn is_rate_limited(&self) -> bool {
        self.status == 429
            || (self.status == 403 && self.rate_limit_remaining.as_deref() == Some("0"))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HttpError {
    Timeout,
    Network,
    /// The address, or one it redirected to, is not on an allowed host.
    Untrusted,
}

/// Performs one exchange and never follows a redirect itself.
pub trait Transport: Send + Sync {
    fn get(&self, request: &Request) -> Result<Response, HttpError>;
}

/// Checks every address before it is requested, so an untrusted host never sees a request.
pub fn get(
    transport: &dyn Transport,
    mut request: Request,
    allowed_hosts: &[&str],
) -> Result<Response, HttpError> {
    for _ in 0..=MAX_REDIRECTS {
        let host = request.url.host_str().unwrap_or_default();
        if request.url.scheme() != "https" || !allowed_hosts.contains(&host) {
            return Err(HttpError::Untrusted);
        }
        let response = transport.get(&request)?;
        if !matches!(response.status, 301 | 302 | 303 | 307 | 308) {
            return Ok(response);
        }
        request.url = response
            .location
            .and_then(|location| request.url.join(&location).ok())
            .ok_or(HttpError::Untrusted)?;
    }
    Err(HttpError::Untrusted)
}

#[cfg(test)]
pub mod fake {
    use std::io::Cursor;
    use std::sync::Mutex;

    use super::*;

    type Answer = Box<dyn Fn(&Request) -> Result<Response, HttpError> + Send + Sync>;

    /// Answers from a closure and records what was asked.
    pub struct FakeTransport {
        answer: Answer,
        pub seen: Mutex<Vec<Request>>,
    }

    impl FakeTransport {
        pub fn new(
            answer: impl Fn(&Request) -> Result<Response, HttpError> + Send + Sync + 'static,
        ) -> Self {
            Self {
                answer: Box::new(answer),
                seen: Mutex::new(Vec::new()),
            }
        }

        pub fn urls(&self) -> Vec<String> {
            let seen = self.seen.lock().unwrap();
            seen.iter().map(|request| request.url.to_string()).collect()
        }
    }

    impl Transport for FakeTransport {
        fn get(&self, request: &Request) -> Result<Response, HttpError> {
            self.seen.lock().unwrap().push(request.clone());
            (self.answer)(request)
        }
    }

    pub fn respond(status: u16, body: impl Into<Vec<u8>>) -> Response {
        Response {
            status,
            etag: None,
            location: None,
            rate_limit_remaining: None,
            body: Box::new(Cursor::new(body.into())),
        }
    }

    pub fn redirect(location: &str) -> Response {
        Response {
            location: Some(location.to_owned()),
            ..respond(302, "")
        }
    }
}
