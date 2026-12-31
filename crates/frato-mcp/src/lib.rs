//! The MCP server of FratoCAD: lets AI agents model, check and list timber structures.
//!
//! The application keeps a [`Bridge`] on the thread that owns its `CommandHost`, starts a server
//! with a [`HostClient`] from it, and calls [`Bridge::serve`] once per frame (or
//! [`Bridge::wait_and_serve`] in a loop when there is no window):
//!
//! ```ignore
//! let bridge = Bridge::new(BridgeConfig { wake: Some(Arc::new(move || ctx.request_repaint())), ..Default::default() });
//! let mut config = McpConfig::new(host.specs().to_vec());
//! config.paths = PathPolicy::none().allow_write(models_folder);
//! let server = McpServer::start_http(bridge.client(), config, HttpOptions::default())?;
//! // show server.http_info() to the user: url and token
//! loop { bridge.serve(&mut host); /* draw the frame */ }
//! ```
//!
//! Tools are generated from the `CommandSpec`s, so a new command reaches agents without work here.
//! Everything async stays inside this crate. The protocol comes from `rmcp`.

mod bridge;
mod catalog;
mod guide;
mod handler;
mod http;
use frato_io_native::paths;
mod picture;
mod results;
mod server;

pub use bridge::{Bridge, BridgeConfig, BridgeError, HostClient};
pub use catalog::{Catalog, Hints, command_id, hints, input_schema, tool_name};
pub use handler::McpConfig;
pub use http::{ENDPOINT, HttpInfo, HttpOptions};
pub use paths::{Access, PathPolicy, PathRefused};
pub use picture::PictureSource;
pub use server::{McpServer, StartError};
