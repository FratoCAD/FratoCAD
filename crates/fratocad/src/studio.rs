//! Pictures of a model on a graphics device of its own, which neither needs nor disturbs the window: for agents
//! and for the parts of the catalogue.

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use frato_command::CommandHost;
use frato_geom::DVec2;
use frato_session::Session;
use frato_viewport::{
    Camera, DisplayMode, GpuContext, RenderView, Renderer, Scene, StandardView, Theme,
};
use serde_json::json;

use crate::{picture, scene};

pub struct Studio {
    gpu: GpuContext,
    renderer: Renderer,
}

impl Studio {
    /// `is_plain` leaves out the patterns of the materials, for a graphics card on which they failed.
    pub fn open(is_plain: bool) -> Result<Self, String> {
        let gpu = GpuContext::headless().map_err(|error| error.to_string())?;
        let renderer = Renderer::with_patterns(&gpu.device, &gpu.queue, !is_plain);
        Ok(Self { gpu, renderer })
    }

    /// The whole model from the side the camera looks from, as a PNG file.
    pub fn take(
        &mut self,
        scene: &Scene,
        mut camera: Camera,
        size: [u32; 2],
        grid: bool,
    ) -> Result<Vec<u8>, String> {
        let [width, height] = size;
        camera.fit(&scene.corners(), DVec2::new(width.into(), height.into()));
        self.renderer.render(
            scene,
            &RenderView {
                camera: &camera,
                size,
                display: DisplayMode::Material,
                theme: &Theme::light(),
                hovered: None,
                grid,
                work_plane: None,
                pixels_per_point: 1.0,
            },
        );
        let read = self.renderer.read_rgba();
        let (pixels, size) = read.map_err(|error| error.to_string())?;
        let mut png = Vec::new();
        picture::encode(&mut png, &pixels, size).map_err(|error| error.to_string())?;
        Ok(png)
    }
}

impl std::fmt::Debug for Studio {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut shown = formatter.debug_tuple("Studio");
        shown.field(&self.gpu.adapter_name).finish()
    }
}

/// Twice what the window shows, so that they are sharp on fine screens.
const SIDE: u32 = 264;
/// How long a single part may take. One that takes longer gets no picture.
const PATIENCE: Duration = Duration::from_secs(60);
/// How often the window hears of new pictures.
const NEWS: Duration = Duration::from_secs(2);

/// Makes the pictures that parts of the catalogue do not have yet, one after the other while the window
/// goes on.
#[derive(Default)]
pub struct Portraits {
    /// Without the patterns of the materials, like the window.
    pub is_plain: bool,
    /// The state of the session when it was asked last.
    asked: Option<u64>,
    waiting: Vec<(String, PathBuf)>,
    now: Option<(Session, PathBuf, Instant)>,
    studio: Option<Studio>,
    /// What went wrong once is not tried again.
    given_up: HashSet<PathBuf>,
    /// Since when there are pictures that nobody has been told about.
    news: Option<Instant>,
}

impl Portraits {
    /// Goes on by one step. `is_wanted` says that somebody looks at the catalogue. True while there is more to do.
    pub fn go_on(&mut self, session: &mut Session, is_wanted: bool) -> bool {
        let state = session.document().revision;
        if is_wanted && self.now.is_none() && self.waiting.is_empty() && self.asked != Some(state) {
            self.asked = Some(state);
            self.waiting = session.parts_without_picture();
            self.waiting
                .retain(|(_, path)| !self.given_up.contains(path));
        }
        if self.now.is_none()
            && let Some((part, path)) = self.waiting.pop()
        {
            match session.hanging("catalog.insert", &json!({ "part": part })) {
                Some((parts, _)) => self.now = Some((parts, path, Instant::now())),
                None => {
                    self.given_up.insert(path);
                }
            }
        }
        if let Some((mut parts, path, since)) = self.now.take() {
            parts.poll();
            if parts.busy() && since.elapsed() < PATIENCE {
                self.now = Some((parts, path, since));
            } else if !parts.busy() && self.take(&mut parts, &path).is_ok() {
                self.news.get_or_insert_with(Instant::now);
            } else {
                self.given_up.insert(path);
            }
        }
        let is_done = self.now.is_none() && self.waiting.is_empty();
        if is_done {
            self.studio = None;
        }
        if self
            .news
            .is_some_and(|since| is_done || since.elapsed() > NEWS)
        {
            self.news = None;
            session.catalog_changed();
        }
        !is_done
    }

    fn take(&mut self, parts: &mut Session, path: &std::path::Path) -> Result<(), String> {
        let mut model = Scene::new();
        scene::carry_over(&parts.scene(), &mut model);
        if model.is_empty() {
            return Err("nothing to see".to_owned());
        }
        let studio = match &mut self.studio {
            Some(open) => open,
            closed => closed.insert(Studio::open(self.is_plain)?),
        };
        let mut camera = Camera::default();
        camera.set_view(StandardView::Isometric);
        let png = studio.take(&model, camera, [SIDE, SIDE], false)?;
        frato_io_native::write_file(path, &png).map_err(|error| error.to_string())
    }
}
