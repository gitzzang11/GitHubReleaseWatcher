//! HTTPS through WinHTTP: the system's TLS, certificates and proxy settings, and nothing to ship.

use std::ffi::c_void;
use std::io::{self, Read};
use std::ptr::{null, null_mut};
use std::time::Instant;

use watcher_core::http::{HttpError, Request, Response, Transport};
use windows_sys::Win32::Networking::WinHttp::{
    ERROR_WINHTTP_TIMEOUT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE,
    WINHTTP_OPTION_REDIRECT_POLICY, WINHTTP_OPTION_REDIRECT_POLICY_NEVER, WINHTTP_QUERY_CUSTOM,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect,
    WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
    WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts,
};

use super::wide;

pub struct WinHttp;

struct Handle(*mut c_void);

impl Handle {
    fn new(raw: *mut c_void) -> Result<Self, HttpError> {
        if raw.is_null() {
            Err(last_error())
        } else {
            Ok(Self(raw))
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle came from a successful WinHTTP call and is closed once.
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn last_error() -> HttpError {
    match io::Error::last_os_error().raw_os_error() {
        Some(code) if code as u32 == ERROR_WINHTTP_TIMEOUT => HttpError::Timeout,
        _ => HttpError::Network,
    }
}

fn ok(result: i32) -> Result<(), HttpError> {
    if result == 0 {
        Err(last_error())
    } else {
        Ok(())
    }
}

fn header(request: &Handle, name: &str) -> Option<String> {
    let name = wide(name);
    let mut buffer = vec![0u16; 8 * 1024];
    let mut size = (buffer.len() * 2) as u32;
    // SAFETY: the buffer holds `size` bytes; on success `size` is what was written.
    let found = unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_CUSTOM,
            name.as_ptr(),
            buffer.as_mut_ptr().cast(),
            &mut size,
            null_mut(),
        )
    };
    (found != 0).then(|| String::from_utf16_lossy(&buffer[..size as usize / 2]))
}

/// Fields close in this order: the request before the connection and the session it belongs to.
struct Body {
    request: Handle,
    _connection: Handle,
    _session: Handle,
    deadline: Option<Instant>,
}

impl Read for Body {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self
            .deadline
            .is_some_and(|deadline| Instant::now() > deadline)
        {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let mut read = 0;
        // SAFETY: the pointer and length describe `buffer`.
        let result = unsafe {
            WinHttpReadData(
                self.request.0,
                buffer.as_mut_ptr().cast(),
                buffer.len().min(u32::MAX as usize) as u32,
                &mut read,
            )
        };
        match ok(result) {
            Ok(()) => Ok(read as usize),
            Err(HttpError::Timeout) => Err(io::ErrorKind::TimedOut.into()),
            Err(_) => Err(io::ErrorKind::ConnectionAborted.into()),
        }
    }
}

impl Transport for WinHttp {
    fn get(&self, request: &Request) -> Result<Response, HttpError> {
        let deadline = request.deadline.map(|limit| Instant::now() + limit);
        let agent = wide(concat!("GitHubReleaseWatcher/", env!("CARGO_PKG_VERSION")));
        let host = wide(request.url.host_str().ok_or(HttpError::Untrusted)?);
        let port = request.url.port_or_known_default().unwrap_or(443);
        let verb = wide("GET");
        let target = wide(&request.url[url::Position::BeforePath..url::Position::AfterQuery]);
        let headers: String = request
            .headers
            .iter()
            .map(|(name, value)| format!("{name}: {value}\r\n"))
            .collect();
        let headers = wide(headers);
        let timeout = request.timeout.as_millis() as i32;
        let policy = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;

        // SAFETY: every string is NUL-terminated and outlives its call, and each handle is owned by
        // a `Handle` that closes it.
        unsafe {
            let session = Handle::new(WinHttpOpen(
                agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                null(),
                null(),
                0,
            ))?;
            ok(WinHttpSetTimeouts(
                session.0, timeout, timeout, timeout, timeout,
            ))?;
            let connection = Handle::new(WinHttpConnect(session.0, host.as_ptr(), port, 0))?;
            let exchange = Handle::new(WinHttpOpenRequest(
                connection.0,
                verb.as_ptr(),
                target.as_ptr(),
                null(),
                null(),
                null(),
                WINHTTP_FLAG_SECURE,
            ))?;
            ok(WinHttpSetOption(
                exchange.0,
                WINHTTP_OPTION_REDIRECT_POLICY,
                (&raw const policy).cast(),
                size_of_val(&policy) as u32,
            ))?;
            let (header_text, header_length) = if request.headers.is_empty() {
                (null(), 0)
            } else {
                (headers.as_ptr(), u32::MAX)
            };
            ok(WinHttpSendRequest(
                exchange.0,
                header_text,
                header_length,
                null(),
                0,
                0,
                0,
            ))?;
            ok(WinHttpReceiveResponse(exchange.0, null_mut()))?;
            let mut status = 0u32;
            let mut size = size_of::<u32>() as u32;
            ok(WinHttpQueryHeaders(
                exchange.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&raw mut status).cast(),
                &mut size,
                null_mut(),
            ))?;
            Ok(Response {
                status: status as u16,
                etag: header(&exchange, "ETag"),
                location: header(&exchange, "Location"),
                rate_limit_remaining: header(&exchange, "X-RateLimit-Remaining"),
                body: Box::new(Body {
                    request: exchange,
                    _connection: connection,
                    _session: session,
                    deadline,
                }),
            })
        }
    }
}
