//! The HTTP server against requests that a client library would never send.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::{
    io::{ErrorKind, Read, Write},
    net::TcpStream,
    time::Duration,
};

use common::App;
use frato_mcp::{HttpInfo, HttpOptions, McpServer};

fn server_with(options: HttpOptions) -> (App, McpServer, HttpInfo) {
    let app = App::start();
    let server = McpServer::start_http(app.client.clone(), app.config(), options).expect("start");
    let info = server.http_info().expect("info").clone();
    (app, server, info)
}

/// Sends one raw request and returns the status code and the whole response text.
fn raw(info: &HttpInfo, head: &str, body: &str) -> (u16, String) {
    let mut stream = TcpStream::connect(info.addr).expect("connect");
    stream.set_read_timeout(Some(Duration::from_secs(10))).ok();
    let request = format!(
        "{head}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).expect("write");
    let mut response = String::new();
    let mut buffer = [0u8; 4096];
    loop {
        match stream.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                response.push_str(&String::from_utf8_lossy(&buffer[..n]));
                if response.contains("\r\n\r\n") {
                    break;
                }
            }
        }
    }
    let status = response
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse().ok())
        .unwrap_or(0);
    (status, response)
}

/// Sends a body in chunks and returns the start of the answer. The server answers and closes while a body that is too big is
/// still on its way; Windows may then reset the connection and drop the answer, and nothing comes back.
fn in_chunks(info: &HttpInfo, body: &str) -> Option<String> {
    let mut stream = TcpStream::connect(info.addr).expect("connect");
    stream.set_read_timeout(Some(Duration::from_secs(10))).ok();
    let head = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n",
        info.addr.port(),
        info.token
    );
    stream.write_all(head.as_bytes()).expect("head");
    let chunk = format!("{:x}\r\n{body}\r\n0\r\n\r\n", body.len());
    let _ = stream.write_all(chunk.as_bytes());
    let mut response = String::new();
    let mut buffer = [0u8; 2048];
    while !response.contains("\r\n\r\n") {
        match stream.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => response.push_str(&String::from_utf8_lossy(&buffer[..n])),
            Err(error) => match error.kind() {
                ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted => return None,
                _ => panic!("{error}, after {response:?}"),
            },
        }
    }
    Some(response)
}

const INIT: &str = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}"#;

fn post(
    info: &HttpInfo,
    extra_headers: &[&str],
    with_token: Option<&str>,
    body: &str,
) -> (u16, String) {
    let port = info.addr.port();
    let mut head = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream"
    );
    if let Some(token) = with_token {
        head.push_str(&format!("\r\nAuthorization: Bearer {token}"));
    }
    for header in extra_headers {
        head.push_str("\r\n");
        head.push_str(header);
    }
    raw(info, &head, body)
}

#[test]
fn only_the_exact_token_opens_the_server() {
    let (_app, _server, info) = server_with(HttpOptions::default());
    let (status, response) = post(&info, &[], None, INIT);
    assert_eq!(status, 401);
    assert!(response.to_lowercase().contains("www-authenticate: bearer"));
    let changed = |at: usize| {
        let mut token = info.token.clone();
        let other = if token[at..].starts_with('a') {
            "b"
        } else {
            "a"
        };
        token.replace_range(at..=at, other);
        token
    };
    for token in [
        changed(0).as_str(),
        changed(63).as_str(),
        "",
        "x",
        &info.token[..63],
        &format!("{}0", info.token),
    ] {
        let (status, _) = post(&info, &[], Some(token), INIT);
        assert_eq!(status, 401, "token {token:?}");
    }
    // Other schemes and the token in the wrong place do not count.
    let port = info.addr.port();
    let head = format!(
        "POST /mcp?token={} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream",
        info.token
    );
    assert_eq!(raw(&info, &head, INIT).0, 401);
    let head = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Basic {}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream",
        info.token
    );
    assert_eq!(raw(&info, &head, INIT).0, 401);
}

#[test]
fn the_token_is_random_and_long() {
    let (_a, _s1, one) = server_with(HttpOptions::default());
    let (_b, _s2, two) = server_with(HttpOptions::default());
    assert_eq!(one.token.len(), 64);
    assert!(one.token.chars().all(|c| c.is_ascii_hexdigit()));
    assert_ne!(one.token, two.token);
    assert!(
        !format!("{one:?}").contains(&one.token),
        "Debug must not show the token"
    );
}

#[test]
fn a_foreign_host_header_is_refused_even_with_the_token() {
    let (_app, _server, info) = server_with(HttpOptions::default());
    let port = info.addr.port();
    for host in [
        "evil.example",
        "evil.example:80",
        &format!("evil.example:{port}"),
        &format!("127.0.0.1:{}", port.wrapping_add(1)),
        "127.0.0.1",
        "",
    ] {
        let head = format!(
            "POST /mcp HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream",
            info.token
        );
        let (status, _) = raw(&info, &head, INIT);
        assert_eq!(status, 403, "host {host:?}");
    }
    // localhost on this port is fine.
    let head = format!(
        "POST /mcp HTTP/1.1\r\nHost: localhost:{port}\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream",
        info.token
    );
    assert_eq!(raw(&info, &head, INIT).0, 200);
}

#[test]
fn a_foreign_origin_is_refused_even_with_the_token() {
    let options = HttpOptions {
        extra_origins: vec!["https://notebook.example:8443".into()],
        ..HttpOptions::default()
    };
    let (_app, _server, info) = server_with(options);
    let port = info.addr.port();
    for origin in [
        "http://evil.example",
        "https://127.0.0.1",
        "https://notebook.example",
        "null",
        &format!("http://127.0.0.1.evil.example:{port}"),
        &format!("http://127.0.0.1:{}", port.wrapping_add(1)),
    ] {
        let origin_header = format!("Origin: {origin}");
        let (status, _) = post(&info, &[origin_header.as_str()], Some(&info.token), INIT);
        assert_eq!(status, 403, "origin {origin:?}");
    }
    for origin in [
        &format!("http://localhost:{port}"),
        "https://notebook.example:8443",
    ] {
        let origin_header = format!("Origin: {origin}");
        let (status, _) = post(&info, &[origin_header.as_str()], Some(&info.token), INIT);
        assert_eq!(status, 200, "origin {origin:?}");
    }
}

#[test]
fn big_bodies_are_refused() {
    let options = HttpOptions {
        max_body_bytes: 2048,
        ..HttpOptions::default()
    };
    let (_app, _server, info) = server_with(options);
    let padding = "x".repeat(10_000);
    let big =
        format!(r#"{{"jsonrpc":"2.0","id":1,"method":"ping","params":{{"pad":"{padding}"}}}}"#);
    let (status, _) = post(&info, &[], Some(&info.token), &big);
    assert_eq!(status, 413);
    // The limit also holds when the size is not declared up front.
    let response = (0..20).find_map(|_| in_chunks(&info, &big));
    let response = response.expect("an answer before the connection is reset");
    assert!(
        response.starts_with("HTTP/1.1 413") || response.starts_with("HTTP/1.1 400"),
        "{response}"
    );
}

#[test]
fn other_paths_do_not_exist() {
    let (_app, _server, info) = server_with(HttpOptions::default());
    let port = info.addr.port();
    for path in [
        "/",
        "/mcp/",
        "/admin",
        "/.well-known/oauth-authorization-server",
    ] {
        let head = format!(
            "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {}",
            info.token
        );
        assert_eq!(raw(&info, &head, "").0, 404, "{path}");
    }
}

#[test]
fn too_many_connections_are_dropped_not_queued() {
    let options = HttpOptions {
        max_connections: 2,
        ..HttpOptions::default()
    };
    let (_app, _server, info) = server_with(options);
    let _a = TcpStream::connect(info.addr).expect("a");
    let _b = TcpStream::connect(info.addr).expect("b");
    std::thread::sleep(Duration::from_millis(200));
    let mut c = TcpStream::connect(info.addr).expect("c");
    c.set_read_timeout(Some(Duration::from_secs(5))).ok();
    let mut buffer = [0u8; 16];
    // The third connection is closed by the server without an answer.
    assert!(matches!(c.read(&mut buffer), Ok(0) | Err(_)));
}
