//! Starting and stopping the server. The async runtime lives inside [`McpServer`]; nothing of it
//! shows in the public interface.

use std::{
    io::{Read, Write},
    net::SocketAddr,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use rmcp::ServiceExt;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    runtime::{Builder, Runtime},
};
use tokio_util::sync::CancellationToken;

use crate::{
    bridge::HostClient,
    handler::{FratoHandler, McpConfig},
    http::{self, HttpInfo, HttpOptions},
};

/// Why the server could not start.
#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error("cannot start the server runtime: {0}")]
    Runtime(std::io::Error),
    #[error("cannot listen on 127.0.0.1: {0}")]
    Bind(std::io::Error),
    #[error("no random token available: {0}")]
    Token(String),
    #[error("cannot start a helper thread: {0}")]
    Thread(std::io::Error),
}

/// A running server. Dropping it stops it; it never waits for a client.
pub struct McpServer {
    runtime: Option<Runtime>,
    stop: CancellationToken,
    finished: Arc<AtomicBool>,
    http: Option<HttpInfo>,
}

fn runtime() -> Result<Runtime, StartError> {
    Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("frato-mcp")
        .enable_all()
        .build()
        .map_err(StartError::Runtime)
}

impl McpServer {
    /// Serves one client on the standard input and output of the process. Nothing else may write
    /// to the standard output while it runs.
    pub fn start_stdio(client: HostClient, config: McpConfig) -> Result<Self, StartError> {
        Self::start_stream(client, config, std::io::stdin(), std::io::stdout())
    }

    /// Serves one client over any pair of blocking streams. [`McpServer::start_stdio`] uses the
    /// process streams; tests and embedders can use pipes.
    pub fn start_stream<R, W>(
        client: HostClient,
        config: McpConfig,
        mut reader: R,
        mut writer: W,
    ) -> Result<Self, StartError>
    where
        R: Read + Send + 'static,
        W: Write + Send + 'static,
    {
        let runtime = runtime()?;
        let stop = CancellationToken::new();
        let finished = Arc::new(AtomicBool::new(false));
        let handler = FratoHandler::new(client, config);

        let (server_side, pump_side) = tokio::io::duplex(64 * 1024);
        let (mut pump_read, mut pump_write) = tokio::io::split(pump_side);

        // Blocking reads of the input go through a channel into the duplex pipe.
        let (in_tx, mut in_rx) = tokio::sync::mpsc::channel::<Vec<u8>>(16);
        std::thread::Builder::new()
            .name("frato-mcp-in".into())
            .spawn(move || {
                let mut buffer = vec![0u8; 16 * 1024];
                loop {
                    match reader.read(&mut buffer) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            let Some(chunk) = buffer.get(..n) else { break };
                            if in_tx.blocking_send(chunk.to_vec()).is_err() {
                                break;
                            }
                        }
                    }
                }
            })
            .map_err(StartError::Thread)?;
        runtime.spawn(async move {
            while let Some(chunk) = in_rx.recv().await {
                if pump_write.write_all(&chunk).await.is_err() {
                    return;
                }
            }
            let _ = pump_write.shutdown().await;
        });

        // The answers go the other way, to a thread that writes them.
        let (out_tx, mut out_rx) = tokio::sync::mpsc::channel::<Vec<u8>>(16);
        std::thread::Builder::new()
            .name("frato-mcp-out".into())
            .spawn(move || {
                while let Some(chunk) = out_rx.blocking_recv() {
                    if writer.write_all(&chunk).is_err() || writer.flush().is_err() {
                        break;
                    }
                }
            })
            .map_err(StartError::Thread)?;
        runtime.spawn(async move {
            let mut buffer = vec![0u8; 16 * 1024];
            loop {
                match pump_read.read(&mut buffer).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let Some(chunk) = buffer.get(..n) else { break };
                        if out_tx.send(chunk.to_vec()).await.is_err() {
                            break;
                        }
                    }
                }
            }
        });

        let (read_half, write_half) = tokio::io::split(server_side);
        let done = finished.clone();
        let stopper = stop.clone();
        runtime.spawn(async move {
            if let Ok(service) = handler.serve((read_half, write_half)).await {
                let token = service.cancellation_token();
                tokio::select! {
                    _ = service.waiting() => {}
                    () = stopper.cancelled() => token.cancel(),
                }
            }
            done.store(true, Ordering::Release);
        });

        Ok(Self {
            runtime: Some(runtime),
            stop,
            finished,
            http: None,
        })
    }

    /// Serves clients over HTTP on 127.0.0.1 only. Every request needs the token in
    /// [`McpServer::http_info`].
    pub fn start_http(
        client: HostClient,
        config: McpConfig,
        options: HttpOptions,
    ) -> Result<Self, StartError> {
        let runtime = runtime()?;
        let stop = CancellationToken::new();
        let finished = Arc::new(AtomicBool::new(false));
        let handler = FratoHandler::new(client, config);
        let info = runtime.block_on(http::start(
            handler,
            options,
            stop.clone(),
            finished.clone(),
        ))?;
        Ok(Self {
            runtime: Some(runtime),
            stop,
            finished,
            http: Some(info),
        })
    }

    /// Address and token of the HTTP server, if this is one.
    pub fn http_info(&self) -> Option<&HttpInfo> {
        self.http.as_ref()
    }

    pub fn http_addr(&self) -> Option<SocketAddr> {
        self.http.as_ref().map(|info| info.addr)
    }

    /// `true` once a stdio client has gone or the server was stopped. An HTTP server runs until it
    /// is stopped.
    pub fn is_finished(&self) -> bool {
        self.finished.load(Ordering::Acquire)
    }

    /// Stops the server. Requests that wait for the application end with an error.
    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        self.stop.cancel();
        self.finished.store(true, Ordering::Release);
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

impl Drop for McpServer {
    fn drop(&mut self) {
        self.shutdown();
    }
}
