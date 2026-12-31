//! Shared helpers: an application thread that owns the real session (with a fake geometry that
//! needs no kernel) and serves the bridge, and shortcuts for talking to the server with a real
//! `rmcp` client.
#![allow(dead_code)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::{
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    },
    thread::JoinHandle,
    time::Duration,
};

use frato_geom::{DVec3, Frame, Mesh, Shape};
use frato_mcp::{Bridge, BridgeConfig, HostClient, McpConfig};
use frato_session::{
    Evaluated, Geometry, GeometryError, SPECS, Session, Solid, StepHead, StepItem,
};
use frato_timber::Part;
use rmcp::{
    Peer, RoleClient,
    model::{CallToolRequestParams, CallToolResult},
    service::RunningService,
};
use serde_json::{Map, Value, json};

/// Volumes are the blank's minus the `Remove` cuts; meshes are the box around the blank.
pub struct Fake;

fn box_mesh(blank: &Shape) -> Mesh {
    let (frame, size): (Frame, DVec3) = match blank {
        Shape::Block { frame, size } => (*frame, *size),
        Shape::Prism {
            frame,
            region,
            height,
        } => {
            let max = region
                .outer()
                .iter()
                .fold((0.0_f64, 0.0_f64), |m, c| (m.0.max(c.x), m.1.max(c.y)));
            (*frame, DVec3::new(max.0, max.1, *height))
        }
        Shape::Cylinder {
            frame,
            radius,
            height,
        } => (*frame, DVec3::new(2.0 * radius, 2.0 * radius, *height)),
        Shape::Body { frame, brep } => {
            let around = brep.bounds().unwrap();
            (frame.moved(around.min).unwrap(), around.size())
        }
    };
    let mut mesh = Mesh::default();
    for i in 0..8u32 {
        let corner = DVec3::new(
            if i & 1 == 0 { 0.0 } else { size.x },
            if i & 2 == 0 { 0.0 } else { size.y },
            if i & 4 == 0 { 0.0 } else { size.z },
        );
        mesh.positions.push(frame.point_to_world(corner));
        mesh.normals.push(DVec3::Z);
    }
    mesh.triangles = vec![
        [0, 2, 1],
        [1, 2, 3],
        [4, 5, 6],
        [5, 7, 6],
        [0, 1, 4],
        [1, 5, 4],
        [2, 6, 3],
        [3, 6, 7],
        [0, 4, 2],
        [2, 4, 6],
        [1, 3, 5],
        [3, 7, 5],
    ];
    mesh
}

impl Geometry for Fake {
    fn evaluate(&self, part: &Part) -> Result<Evaluated, GeometryError> {
        let removed: f64 = part
            .cuts
            .iter()
            .map(|c| match &c.cut {
                frato_geom::Cut::Remove(shape) => shape.volume(),
                frato_geom::Cut::Trim(_) => 0.0,
            })
            .sum();
        Ok(Evaluated {
            solid: Solid::new(part.blank.clone()),
            volume: (part.blank.volume() - removed).max(0.0),
            mesh: Arc::new(box_mesh(&part.blank)),
        })
    }

    fn step(&self, _: &StepHead<'_>, items: &[StepItem<'_>]) -> Result<String, GeometryError> {
        let mut text = String::from("FAKE-STEP\n");
        for item in items {
            let shape = item
                .solid
                .get::<Shape>()
                .ok_or_else(|| GeometryError::new("foreign solid"))?;
            text.push_str(&format!("{} {:?}\n", item.name, shape.volume()));
        }
        Ok(text)
    }
}

pub const RUN: u8 = 0;
pub const PAUSE: u8 = 1;
pub const CLOSE: u8 = 2;
pub const REFUSE: u8 = 3;

/// The application: a thread that owns the host and serves the bridge in a loop.
pub struct App {
    pub client: HostClient,
    mode: Arc<AtomicU8>,
    thread: Option<JoinHandle<()>>,
}

impl App {
    pub fn start() -> Self {
        Self::start_with(BridgeConfig::default())
    }

    pub fn start_with(config: BridgeConfig) -> Self {
        let bridge = Bridge::new(config);
        let client = bridge.client();
        let mode = Arc::new(AtomicU8::new(RUN));
        let seen = mode.clone();
        let thread = std::thread::spawn(move || {
            let mut session = Session::with_workers(Arc::new(Fake), 2);
            loop {
                match seen.load(Ordering::Acquire) {
                    CLOSE => {
                        bridge.close();
                        break;
                    }
                    REFUSE => bridge.refuse(),
                    PAUSE => std::thread::sleep(Duration::from_millis(5)),
                    _ => {
                        bridge.wait_and_serve(&mut session, Duration::from_millis(5));
                        session.poll();
                    }
                }
            }
        });
        Self {
            client,
            mode,
            thread: Some(thread),
        }
    }

    pub fn config(&self) -> McpConfig {
        McpConfig::new(SPECS.to_vec())
    }

    /// Stops serving and waits until the application thread has noticed.
    pub fn pause(&self) {
        self.set(PAUSE);
        std::thread::sleep(Duration::from_millis(100));
    }

    pub fn set(&self, mode: u8) {
        self.mode.store(mode, Ordering::Release);
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.set(CLOSE);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub type Client = RunningService<RoleClient, ()>;

pub fn args(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

pub async fn call(client: &Peer<RoleClient>, tool: &str, arguments: Value) -> CallToolResult {
    let params = CallToolRequestParams::new(tool.to_string()).with_arguments(args(arguments));
    match client.call_tool(params).await {
        Ok(result) => result,
        Err(error) => panic!("protocol error for {tool}: {error}"),
    }
}

pub fn structured(result: &CallToolResult) -> &Value {
    result
        .structured_content
        .as_ref()
        .unwrap_or_else(|| panic!("no structured content: {result:?}"))
}

pub fn text(result: &CallToolResult) -> String {
    result
        .content
        .iter()
        .filter_map(|block| block.as_text().map(|t| t.text.clone()))
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn is_error(result: &CallToolResult) -> bool {
    result.is_error == Some(true)
}

pub fn error_kind(result: &CallToolResult) -> String {
    structured(result)["error"]["kind"]
        .as_str()
        .unwrap_or("")
        .to_string()
}

/// A beam between two points with a name.
pub fn beam(start: [f64; 3], end: [f64; 3], name: &str) -> Value {
    json!({ "start": start, "end": end, "name": name })
}
