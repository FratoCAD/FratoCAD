//! The HTTP transport: streamable HTTP on 127.0.0.1, guarded by a random token.
//!
//! Every request passes these checks before the MCP layer sees it, cheapest first:
//! 1. the path is `/mcp`;
//! 2. the `Host` header names the loopback address and this port (DNS rebinding);
//! 3. an `Origin` header, if there is one, is a loopback origin on this port or one that the
//!    caller listed (browser pages of other sites send their own origin);
//! 4. `Authorization: Bearer <token>` holds the random token, compared in constant time;
//! 5. the declared body size is within the limit (the MCP layer limits the streamed size too);
//! 6. a request that would open a new session is refused while the session limit is reached.
//!
//! The number of open connections is limited, and a connection that does not finish its request
//! headers in time is closed.

use std::{
    convert::Infallible,
    fmt,
    net::{Ipv4Addr, SocketAddr},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use bytes::Bytes;
use http::{HeaderMap, Method, Request, Response, StatusCode, header};
use http_body_util::{BodyExt, Full, combinators::BoxBody};
use hyper::{body::Incoming, server::conn::http1, service::service_fn};
use hyper_util::rt::{TokioIo, TokioTimer};
use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
};
use tokio::{net::TcpListener, sync::Semaphore};
use tokio_util::sync::CancellationToken;

use crate::{handler::FratoHandler, server::StartError};

/// The path of the MCP endpoint.
pub const ENDPOINT: &str = "/mcp";

/// Settings of the HTTP server.
#[derive(Debug, Clone)]
pub struct HttpOptions {
    /// Port on 127.0.0.1; 0 picks a free one.
    pub port: u16,
    /// The largest request body in bytes.
    pub max_body_bytes: usize,
    /// How many MCP sessions may be open at the same time.
    pub max_sessions: usize,
    /// How many connections may be open at the same time.
    pub max_connections: usize,
    /// Further `Origin` values to accept, with scheme and port, for example a local web page.
    /// Loopback origins on this port are always accepted.
    pub extra_origins: Vec<String>,
}

impl Default for HttpOptions {
    fn default() -> Self {
        Self {
            port: 0,
            max_body_bytes: 1024 * 1024,
            max_sessions: 8,
            max_connections: 32,
            extra_origins: Vec::new(),
        }
    }
}

/// Where the HTTP server listens and the token that its clients need.
#[derive(Clone)]
pub struct HttpInfo {
    pub addr: SocketAddr,
    /// Random, 64 hex characters, new for every start. Treat it like a password: show it only to
    /// the user, never write it to a log.
    pub token: String,
}

impl HttpInfo {
    pub fn url(&self) -> String {
        format!("http://{}{ENDPOINT}", self.addr)
    }
}

impl fmt::Debug for HttpInfo {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("HttpInfo")
            .field("addr", &self.addr)
            .field("token", &"<hidden>")
            .finish()
    }
}

type Body = BoxBody<Bytes, Infallible>;

struct Shared {
    service: StreamableHttpService<FratoHandler, LocalSessionManager>,
    manager: Arc<LocalSessionManager>,
    token: String,
    hosts: Vec<String>,
    origins: Vec<String>,
    max_body: usize,
    max_sessions: usize,
    /// Serialises the requests that open a session, so that the limit is exact.
    gate: tokio::sync::Mutex<()>,
}

fn reply(status: StatusCode, text: &'static str) -> Response<Body> {
    let mut response = Response::new(Full::new(Bytes::from_static(text.as_bytes())).boxed());
    *response.status_mut() = status;
    response
}

/// Compares in time that depends only on the length of `expected`.
fn constant_time_eq(expected: &[u8], given: &[u8]) -> bool {
    let mut diff = u8::from(expected.len() != given.len());
    for (index, byte) in expected.iter().enumerate() {
        let other = given.get(index).copied().unwrap_or(0);
        diff |= byte ^ other;
    }
    std::hint::black_box(diff) == 0
}

fn single_header(headers: &HeaderMap, name: header::HeaderName) -> Result<Option<&str>, ()> {
    let mut values = headers.get_all(name).iter();
    let Some(first) = values.next() else {
        return Ok(None);
    };
    if values.next().is_some() {
        return Err(());
    }
    first.to_str().map(Some).map_err(|_| ())
}

impl Shared {
    fn token_ok(&self, headers: &HeaderMap) -> bool {
        let Ok(Some(value)) = single_header(headers, header::AUTHORIZATION) else {
            return false;
        };
        let Some((scheme, token)) = value.split_once(' ') else {
            return false;
        };
        let scheme_ok = scheme.eq_ignore_ascii_case("bearer");
        let token_ok = constant_time_eq(self.token.as_bytes(), token.trim().as_bytes());
        scheme_ok & token_ok
    }

    fn host_ok(&self, headers: &HeaderMap) -> bool {
        match single_header(headers, header::HOST) {
            Ok(Some(host)) => {
                let host = host.to_ascii_lowercase();
                self.hosts.contains(&host)
            }
            _ => false,
        }
    }

    fn origin_ok(&self, headers: &HeaderMap) -> bool {
        match single_header(headers, header::ORIGIN) {
            Ok(None) => true,
            Ok(Some(origin)) => {
                let origin = origin.to_ascii_lowercase();
                self.origins.contains(&origin)
            }
            Err(()) => false,
        }
    }

    async fn respond(&self, request: Request<Incoming>) -> Response<Body> {
        if request.uri().path() != ENDPOINT {
            return reply(StatusCode::NOT_FOUND, "Not Found");
        }
        let headers = request.headers();
        if !self.host_ok(headers) {
            return reply(
                StatusCode::FORBIDDEN,
                "Forbidden: Host header is not allowed",
            );
        }
        if !self.origin_ok(headers) {
            return reply(StatusCode::FORBIDDEN, "Forbidden: Origin is not allowed");
        }
        if !self.token_ok(headers) {
            let mut response = reply(StatusCode::UNAUTHORIZED, "Unauthorized");
            response.headers_mut().insert(
                header::WWW_AUTHENTICATE,
                header::HeaderValue::from_static("Bearer realm=\"frato-mcp\""),
            );
            return response;
        }
        let too_big = match single_header(headers, header::CONTENT_LENGTH) {
            Ok(Some(length)) => length
                .parse::<usize>()
                .map_or(true, |length| length > self.max_body),
            Ok(None) => false,
            Err(()) => true,
        };
        if too_big {
            return reply(StatusCode::PAYLOAD_TOO_LARGE, "Payload Too Large");
        }
        let opens_session =
            request.method() == Method::POST && !headers.contains_key("mcp-session-id");
        if opens_session {
            let _gate = self.gate.lock().await;
            if self.manager.sessions.read().await.len() >= self.max_sessions {
                return reply(StatusCode::SERVICE_UNAVAILABLE, "Too many open sessions");
            }
            return self.service.handle(request).await;
        }
        self.service.handle(request).await
    }
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(char::from(
            DIGITS.get(usize::from(byte >> 4)).copied().unwrap_or(b'0'),
        ));
        out.push(char::from(
            DIGITS.get(usize::from(byte & 15)).copied().unwrap_or(b'0'),
        ));
    }
    out
}

/// Binds the listener, starts the accept loop on the current runtime and returns the address and
/// the token.
pub(crate) async fn start(
    handler: FratoHandler,
    options: HttpOptions,
    stop: CancellationToken,
    finished: Arc<AtomicBool>,
) -> Result<HttpInfo, StartError> {
    let mut random = [0u8; 32];
    getrandom::fill(&mut random).map_err(|error| StartError::Token(error.to_string()))?;
    let token = hex(&random);

    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, options.port))
        .await
        .map_err(StartError::Bind)?;
    let addr = listener.local_addr().map_err(StartError::Bind)?;
    let port = addr.port();

    let hosts = vec![
        format!("127.0.0.1:{port}"),
        format!("localhost:{port}"),
        format!("[::1]:{port}"),
    ];
    let mut origins = vec![
        format!("http://127.0.0.1:{port}"),
        format!("http://localhost:{port}"),
        format!("http://[::1]:{port}"),
    ];
    origins.extend(
        options
            .extra_origins
            .iter()
            .map(|origin| origin.to_ascii_lowercase()),
    );

    let manager = Arc::new({
        let mut manager = LocalSessionManager::default();
        manager.session_config.keep_alive = Some(Duration::from_secs(15 * 60));
        manager
    });
    let config = StreamableHttpServerConfig::default()
        .with_allowed_hosts(hosts.clone())
        .with_allowed_origins(origins.clone())
        .with_max_request_body_bytes(options.max_body_bytes)
        .with_cancellation_token(stop.child_token());
    let service = StreamableHttpService::new(move || Ok(handler.clone()), manager.clone(), config);
    let shared = Arc::new(Shared {
        service,
        manager,
        token: token.clone(),
        hosts,
        origins,
        max_body: options.max_body_bytes,
        max_sessions: options.max_sessions.max(1),
        gate: tokio::sync::Mutex::new(()),
    });
    let connections = Arc::new(Semaphore::new(options.max_connections.max(1)));

    tokio::spawn(async move {
        loop {
            let accepted = tokio::select! {
                accepted = listener.accept() => accepted,
                () = stop.cancelled() => break,
            };
            let Ok((stream, _peer)) = accepted else {
                // A failed accept (for example too many open files) must not spin.
                tokio::time::sleep(Duration::from_millis(50)).await;
                continue;
            };
            let Ok(permit) = connections.clone().try_acquire_owned() else {
                drop(stream);
                continue;
            };
            let shared = shared.clone();
            let stop = stop.clone();
            tokio::spawn(async move {
                let io = TokioIo::new(stream);
                let service = service_fn(move |request: Request<Incoming>| {
                    let shared = shared.clone();
                    async move { Ok::<_, Infallible>(shared.respond(request).await) }
                });
                let connection = http1::Builder::new()
                    .timer(TokioTimer::new())
                    .header_read_timeout(Duration::from_secs(10))
                    .serve_connection(io, service);
                tokio::select! {
                    _ = connection => {}
                    () = stop.cancelled() => {}
                }
                drop(permit);
            });
        }
        finished.store(true, Ordering::Release);
    });

    Ok(HttpInfo { addr, token })
}
