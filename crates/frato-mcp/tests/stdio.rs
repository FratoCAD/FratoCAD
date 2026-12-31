//! The stdio transport with a real client. This target has no test harness: started by `cargo
//! test` it is the test; started with `FRATO_MCP_CHILD` set it is the server that the test spawns,
//! so the crate needs no binary of its own. cargo-nextest asks each program for the names of its
//! tests, so it answers `--list` as a harness would.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::{sync::Arc, time::Duration};

use common::{Fake, beam, call, error_kind, is_error, structured};
use frato_command::CommandHost;
use frato_mcp::{Bridge, BridgeConfig, McpConfig, McpServer, PathPolicy};
use frato_session::{SPECS, Session};
use rmcp::{
    ServiceExt,
    transport::{TokioChildProcess, child_process::process_wrap::tokio::CommandWrap},
};
use serde_json::json;

/// The application of a headless program: a session, served in a loop until the client is gone.
fn child(folder: Option<String>) {
    let mut session = Session::with_workers(Arc::new(Fake), 2);
    let bridge = Bridge::new(BridgeConfig::default());
    let mut config = McpConfig::new(session.specs().to_vec());
    if let Some(folder) = folder {
        config.paths = PathPolicy::none().allow_write(folder);
    }
    let server = McpServer::start_stdio(bridge.client(), config).expect("start");
    while !server.is_finished() {
        bridge.wait_and_serve(&mut session, Duration::from_millis(20));
        session.poll();
    }
    bridge.close();
}

fn main() {
    if std::env::var_os("FRATO_MCP_CHILD").is_some() {
        child(std::env::var("FRATO_MCP_FOLDER").ok());
        return;
    }
    let asked = |word: &str| std::env::args().any(|argument| argument == word);
    if asked("--list") {
        if !asked("--ignored") {
            println!("a_client_works_with_a_server_over_stdio: test");
        }
        return;
    }
    let folder = tempfile::tempdir().expect("folder");
    let exe = std::env::current_exe().expect("own path");
    let folder_text = folder.path().to_string_lossy().into_owned();
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("runtime");
    rt.block_on(async {
        let command = CommandWrap::with_new(exe, |command| {
            command
                .env("FRATO_MCP_CHILD", "1")
                .env("FRATO_MCP_FOLDER", &folder_text);
        });
        let transport = TokioChildProcess::new(command).expect("spawn the server");
        let client = ().serve(transport).await.expect("connect over stdio");

        let tools = client.list_all_tools().await.expect("tools");
        assert_eq!(
            tools.len(),
            SPECS.len() + 5,
            "no picture tool without a source"
        );
        let made = call(
            &client,
            "beam__create",
            beam([0.0; 3], [1000.0, 0.0, 0.0], "a"),
        )
        .await;
        assert!(!is_error(&made), "{made:?}");
        assert_eq!(structured(&made)["created"][0]["id"], json!(1));
        let same = call(&client, "beam__create", beam([0.0; 3], [0.0; 3], "x")).await;
        assert_eq!(error_kind(&same), "bad_parameter");
        // The folder rule arrives in the child as well.
        let outside = call(
            &client,
            "file__save",
            json!({ "path": "C:\\Windows\\evil.frato" }),
        )
        .await;
        assert_eq!(error_kind(&outside), "path_refused");
        let inside = format!("{folder_text}\\m.frato");
        let saved = call(&client, "file__save", json!({ "path": inside })).await;
        assert!(!is_error(&saved), "{saved:?}");

        // The child leaves its loop and exits when its input closes; the transport waits for it.
        let ended = tokio::time::timeout(Duration::from_secs(20), client.cancel()).await;
        assert!(ended.is_ok(), "the server outlived its client");
    });
    println!("stdio: ok");
}
