//! The wgpu renderer. It draws a [`Scene`] into its own multisampled target and resolves it to a
//! texture that egui shows or that is read back as a picture.

mod buffers;
mod cuts;
mod foam;
mod guides;
mod letters;
mod matter;
mod meshes;
mod parts;
mod pattern;
mod pipelines;
mod shade;
mod store;

use std::cell::Cell;
use std::ops::Range;
use std::time::{Duration, Instant};

use bytemuck::{Pod, Zeroable};
use egui::epaint::text::FontDefinitions;
use frato_geom::{Aabb, DVec2, DVec3};
use frato_materials::Filling;
use glam::DMat4;

use crate::aids::AidShape;
use crate::camera::{Camera, Projection};
use crate::foam::Foam;
use crate::gpu::GpuError;
use crate::labels::highlight_color;
use crate::picking::Target;
use crate::scene::{Entry, Highlight, ItemId, Material, Scene, world_corners};
use crate::section::MOST_PLANES;
use crate::theme::{Rgb, Theme};
use crate::workplane::WorkPlane;
use buffers::List;
use cuts::Cuts;
use foam::Skin;
pub(crate) use guides::axis_length;
use guides::{AidLines, endless_lines, grid_instances, plane_instances};
use letters::{Letters, Sheet};
use meshes::mesh_key;
use parts::{PartLook, Parts, Sight};
use pipelines::{Layouts, Pipelines};
use shade::{FLOOR_SIDE, Floor, Shade, Sheets, contact_steps, floor_steps};
use store::{Bound, EDGE_CORNERS, Store};

pub const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SAMPLES: u32 = 4;

/// The ways to show the model. The first four are for work on the screen; [`Shading`] has what can be
/// chosen besides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DisplayMode {
    /// All edges in the colour of their part, see-through.
    Wireframe,
    /// The same without the edges that are hidden: the bodies are filled with the ground.
    HiddenLine,
    /// Solid bodies in plain colours, see [`SceneItem::paint`](crate::SceneItem::paint).
    Colour,
    /// Solid bodies that show what they are made of.
    #[default]
    Material,
    /// Dark lines on white paper, without those that are hidden. For pictures and quick prints; the
    /// ground grid is left out.
    Paper,
}

impl DisplayMode {
    /// Those for work on the screen, in their order.
    pub const WORK: [Self; 4] = [
        Self::Wireframe,
        Self::HiddenLine,
        Self::Colour,
        Self::Material,
    ];

    /// The next one of [`Self::WORK`], round and round.
    pub fn next(self) -> Self {
        match self {
            Self::Wireframe => Self::HiddenLine,
            Self::HiddenLine => Self::Colour,
            Self::Colour => Self::Material,
            Self::Material | Self::Paper => Self::Wireframe,
        }
    }

    pub fn on_paper(self) -> bool {
        self == Self::Paper
    }

    /// Bodies with light and shade.
    pub fn is_shaded(self) -> bool {
        matches!(self, Self::Colour | Self::Material)
    }

    /// Lines in the colours of the parts, on the ground of the window.
    fn has_coloured_lines(self) -> bool {
        matches!(self, Self::Wireframe | Self::HiddenLine)
    }

    /// Whether the colours that were given to parts can be seen.
    pub fn has_colours(self) -> bool {
        self == Self::Colour || self.has_coloured_lines()
    }

    /// Whether what lies behind a solid is drawn, too, so that it can be picked and snapped to.
    pub fn see_through(self, shading: Shading) -> bool {
        self == Self::Wireframe || !self.is_shaded() && shading.hidden
    }
}

/// What can be chosen for the ways to show the model. The first three make shaded pictures more than flat
/// colours and take time to draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shading {
    /// Corners and gaps are darker, because less light gets there.
    pub contact: bool,
    /// The model throws a soft shadow on the ground.
    pub ground: bool,
    /// How strongly one sees what things are made of ([`Material`]), in percent. At 0 they have one colour.
    pub grain: u8,
    /// Shaded bodies have lines along their edges.
    pub edges: bool,
    /// Hidden edges are dashed where they are left out otherwise: [`DisplayMode::HiddenLine`] and
    /// [`DisplayMode::Paper`].
    pub hidden: bool,
}

impl Shading {
    /// Flat colours in the light of the lamps, and what costs no time as usual.
    pub fn none() -> Self {
        Self {
            contact: false,
            ground: false,
            grain: 0,
            ..Self::default()
        }
    }
}

impl Default for Shading {
    fn default() -> Self {
        Self {
            contact: true,
            ground: true,
            grain: 50,
            edges: true,
            hidden: false,
        }
    }
}

/// What to draw and how.
pub struct RenderView<'a> {
    pub camera: &'a Camera,
    /// Picture size in pixels.
    pub size: [u32; 2],
    pub display: DisplayMode,
    pub theme: &'a Theme,
    pub hovered: Option<ItemId>,
    pub grid: bool,
    /// Drawn discreetly when set.
    pub work_plane: Option<&'a WorkPlane>,
    /// Physical pixels per point: line widths scale with it.
    pub pixels_per_point: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Globals {
    view_proj: [f32; 16],
    viewport: [f32; 4],
    light: [f32; 4],
    fill: [f32; 4],
    forward: [f32; 4],
    right: [f32; 4],
    up: [f32; 4],
    clip: [f32; 4],
    selection: [f32; 4],
    hover: [f32; 4],
    sky: [f32; 4],
    ground: [f32; 4],
    bg_top: [f32; 4],
    bg_bottom: [f32; 4],
    finding: [f32; 4],
    partner: [f32; 4],
    cut: [f32; 4],
    cut_line: [f32; 4],
    pixel: [f32; 4],
    eye: [f32; 4],
    floor: [f32; 4],
    planes: [[f32; 4]; MOST_PLANES],
}

/// What the shader reads for one draw call; the meaning of the fields is explained there.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ItemUniform {
    model: [f32; 16],
    color: [f32; 4],
    state: [f32; 4],
    extra: [f32; 4],
    matter: [f32; 4],
}

struct Targets {
    size: [u32; 2],
    msaa: wgpu::TextureView,
    depth: wgpu::TextureView,
    resolve: wgpu::Texture,
    /// The picture as plain `Rgba8Unorm`: egui expects gamma-encoded texels.
    resolve_view: wgpu::TextureView,
    /// The same texture seen as sRGB, the render target.
    resolve_target: wgpu::TextureView,
}

pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipelines: Pipelines,
    globals_buf: wgpu::Buffer,
    shade: Shade,
    shading: Shading,
    item_layout: wgpu::BindGroupLayout,
    item_buf: wgpu::Buffer,
    item_bg: wgpu::BindGroup,
    item_capacity: usize,
    stride: usize,
    /// Grid, work plane and aids without ends: lines that are new in every frame.
    loose: List,
    store: Store,
    /// The data of the elements that are drawn, in the order of the calls.
    copies: List,
    aids: Option<AidLines>,
    cuts: Cuts,
    parts: Parts,
    letters: Letters,
    hovered: Option<Target>,
    skin: Option<Skin>,
    targets: Option<Targets>,
    generation: u64,
    /// Of the last picture.
    calls: Cell<u32>,
}

fn srgb_to_linear_f(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

pub(crate) fn linear(rgb: Rgb, alpha: f32) -> [f32; 4] {
    let [r, g, b] = rgb;
    let f = |c: u8| srgb_to_linear_f(f32::from(c) / 255.0);
    [f(r), f(g), f(b), alpha]
}

fn linear_f(rgb: [f32; 3]) -> [f32; 3] {
    rgb.map(srgb_to_linear_f)
}

/// A switch as the shader reads it.
fn on(switch: bool) -> f32 {
    f32::from(u8::from(switch))
}

fn highlight_number(highlight: Option<Highlight>) -> f32 {
    match highlight {
        None => 0.0,
        Some(Highlight::Finding) => 1.0,
        Some(Highlight::Partner) => 2.0,
        Some(Highlight::Preview) => 3.0,
    }
}

fn item_model(entry: &Entry, centre: DVec3, eye: DVec3) -> [f32; 16] {
    let f = &entry.item.frame;
    let origin = f.point_to_world(centre) - eye;
    DMat4::from_cols(
        f.x().extend(0.0),
        f.y().extend(0.0),
        f.z().extend(0.0),
        origin.extend(1.0),
    )
    .as_mat4()
    .to_cols_array()
}

fn moved(origin: DVec3) -> [f32; 16] {
    DMat4::from_translation(origin).as_mat4().to_cols_array()
}

/// The numbers of the shader (`matter.wgsl`).
fn kind_number(material: Material) -> f32 {
    match material {
        Material::Plain => 0.0,
        Material::Timber => 1.0,
        Material::Glued => 2.0,
        Material::Planks => 3.0,
        Material::Strands => 4.0,
        Material::Board => 5.0,
        Material::Wool => 6.0,
        Material::Felt => 7.0,
        Material::Beads => 8.0,
        Material::Foam => 9.0,
        Material::Brick => 10.0,
        Material::SandLime => 11.0,
        Material::Aerated => 12.0,
        Material::Veneer => 13.0,
        Material::Chips => 14.0,
        Material::Cross => 15.0,
        Material::Concrete => 16.0,
        Material::Plaster => 17.0,
        Material::Gravel => 18.0,
        Material::Gypsum => 19.0,
    }
}

/// The tree an item was cut from, always the same one for an item: a number for all that is left to chance
/// in it, and where its heart lies, seen from the middle of the section. Most hearts are in the timber or
/// close by.
fn trunk(id: ItemId, start: f64) -> [f32; 4] {
    let mixed = id.wrapping_add(1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let share = |shift: u32| ((mixed >> shift) & 0xffff) as f32 / 65535.0;
    let (sin, cos) = (share(16) * std::f32::consts::TAU).sin_cos();
    let far = 25.0 + 170.0 * share(32).powi(2);
    [share(48) * 65535.0, cos * far, sin * far, start as f32]
}

/// The same for an item as its material wants it: glued timber has lamellas instead of one heart, and they are
/// those that a cut shows; cross-laminated panels have layers; and what is no wood lies in the body as its frame says,
/// so it needs only the middle of the mesh.
fn trunk_of(entry: &Entry, centre: DVec3) -> [f32; 4] {
    let [seed, y, z, start] = trunk(entry.item.id, centre.x);
    match entry.local_bounds() {
        Some(bounds) if entry.item.material == Material::Glued => {
            let each = Filling::lamella(bounds.size().z).max(1e-3);
            let first = (centre.z - bounds.min.z) / each;
            [seed, each as f32, first as f32, start]
        }
        Some(bounds) if entry.item.material == Material::Cross => {
            let [each, first] = matter::layers(bounds, centre);
            [seed, each as f32, first as f32, start]
        }
        _ if entry.item.material.lies_in_body() => [seed, centre.y as f32, centre.z as f32, start],
        _ => [seed, y, z, start],
    }
}

/// One draw call for something that is not a mesh: which uniform and what of the list.
struct Draw {
    slot: usize,
    range: Range<u32>,
}

/// One draw call for elements with the same mesh: which of the copies.
struct Batch {
    mesh: usize,
    copies: Range<u32>,
}

/// Elements in the order they are drawn, each with its mesh.
type Row = Vec<(usize, ItemUniform)>;

/// The draw calls for the items of a scene.
#[derive(Default)]
struct Draws {
    uniforms: Vec<ItemUniform>,
    copies: Vec<ItemUniform>,
    /// Solid timber and what has no pattern.
    faces: Vec<Batch>,
    /// What has any other pattern. Sheets and masonry hide the timbers behind them, so they are drawn first.
    others: Vec<Batch>,
    cuts: Vec<Draw>,
    edges: Vec<Batch>,
    hidden: Vec<Batch>,
    /// Selected and hidden by others.
    behind: Vec<Batch>,
    /// Their slots are numbers of copies.
    cut_lines: Vec<Draw>,
    ghosts: Vec<Batch>,
    ghost_cuts: Vec<Draw>,
    ghost_edges: Vec<Batch>,
    accents: Vec<Batch>,
    aids: Vec<Draw>,
}

impl Draws {
    fn slot(&mut self, uniform: ItemUniform) -> usize {
        self.uniforms.push(uniform);
        self.uniforms.len() - 1
    }

    fn copy(&mut self, item: ItemUniform) -> usize {
        self.copies.push(item);
        self.copies.len() - 1
    }

    /// One call for neighbours with the same mesh. The order stays, since of edges that lie over each other the
    /// last one is seen.
    fn batches<'a>(
        &mut self,
        row: impl IntoIterator<Item = &'a (usize, ItemUniform)>,
    ) -> Vec<Batch> {
        let mut batches: Vec<Batch> = Vec::new();
        for (mesh, item) in row {
            let at = u32::try_from(self.copy(*item)).unwrap_or(u32::MAX);
            match batches.last_mut() {
                Some(last) if last.mesh == *mesh => last.copies.end = at.saturating_add(1),
                _ => batches.push(Batch {
                    mesh: *mesh,
                    copies: at..at.saturating_add(1),
                }),
            }
        }
        batches
    }
}

/// Settings that are the same for the whole picture.
#[derive(Clone, Copy)]
struct Look<'a> {
    theme: &'a Theme,
    display: DisplayMode,
    hovered: Option<ItemId>,
    eye: DVec3,
    /// Line widths scale with it.
    scale: f32,
}

/// Lines beside the picture reach into it by less than this, in points.
const RIM: f32 = 8.0;

/// Corners of a line.
const LINE: u32 = 6;

/// How the edges of a body are drawn; the shader has the rest.
struct Pen {
    color: [f32; 4],
    alpha: f32,
    /// 1 is the usual one.
    width: f32,
    /// Steps before others in the same plane; the shader explains them.
    steps: f32,
    /// What is left of the strength of an edge that has no room between its neighbours.
    least: f32,
    /// Also those at the back of the body.
    through: bool,
}

impl Pen {
    fn uniform(&self, model: [f32; 16], scale: f32, cut: f32) -> ItemUniform {
        let [r, g, b, _] = self.color;
        ItemUniform {
            model,
            color: [r, g, b, self.alpha],
            state: [on(self.through), self.least, self.width * scale, self.steps],
            extra: [0.0, 0.0, cut, 0.0],
            matter: [0.0; 4],
        }
    }

    /// The outline alone, faint, where something else hides it.
    fn behind(&self, model: [f32; 16], scale: f32, cut: f32) -> ItemUniform {
        const OUTLINE: f32 = -1.0;
        let mut uniform = self.uniform(model, scale, cut);
        uniform.extra[3] = OUTLINE;
        uniform
    }

    /// The same edges, thinner and dashed.
    fn hidden(&self, model: [f32; 16], scale: f32, cut: f32) -> ItemUniform {
        const DASHED: f32 = 1.0;
        let pen = Self {
            alpha: self.alpha * 0.7,
            width: self.width * 0.8,
            least: 0.6,
            through: true,
            ..*self
        };
        let mut uniform = pen.uniform(model, scale, cut);
        uniform.extra[3] = DASHED;
        uniform
    }
}

/// An edge stands half a step before the face it belongs to, so it is behind a face one step higher.
const HALF: f32 = 0.5;
/// Steps of the small parts, and those that a face made by the section has besides those of its body.
/// The shader has the same numbers.
const PART_STEPS: f32 = 12.0;
const CUT_STEPS: f32 = 13.0;
/// The outline of what is selected or under the cursor goes over all others in its place.
const ACCENT_STEPS: f32 = 12.0;
/// Up to this many selected parts are also outlined where others hide them. More would be a tangle.
const SEEN_THROUGH: usize = 24;

/// The colour of the edges: that of the theme with a share of what they are drawn on.
fn ink(theme: &Theme, [r, g, b]: [f32; 3], share: f32) -> [f32; 4] {
    let [er, eg, eb, _] = linear(theme.edge, 1.0);
    let mix = |edge: f32, face: f32| edge + (face - edge) * share;
    [mix(er, r), mix(eg, g), mix(eb, b), 1.0]
}

/// How bright a colour is, as light.
fn luminance([r, g, b]: [f32; 3]) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// The colour of a part for its lines on the ground of the window.
fn line_colour(theme: &Theme, own: [f32; 3]) -> [f32; 3] {
    // The least for text is 4.5.
    lines_on(theme, own, 5.0)
}

/// A colour for lines on the ground of the window. It keeps its hue and becomes as dark on a light ground, or as
/// light on a dark one, as this contrast after WCAG 2 takes. All colours are linear.
pub(crate) fn lines_on(theme: &Theme, own: [f32; 3], contrast: f32) -> [f32; 3] {
    const GLARE: f32 = 0.05;
    let ground = [theme.background_top, theme.background_bottom].map(|rgb| {
        let [r, g, b, _] = linear(rgb, 1.0);
        luminance([r, g, b])
    });
    let bright = luminance(own);
    if theme.light {
        let darker = ground.into_iter().fold(1.0, f32::min);
        let most = ((darker + GLARE) / contrast - GLARE).max(0.0);
        return own.map(|c| c * (most / bright.max(1e-6)).min(1.0));
    }
    let lighter = ground.into_iter().fold(0.0, f32::max);
    let least = ((lighter + GLARE) * contrast - GLARE).min(1.0);
    if bright >= least {
        return own;
    }
    // As far as the colour itself can get lighter, and then towards white.
    let top = own.into_iter().fold(1e-3, f32::max);
    let full = own.map(|c| c * (least / bright.max(1e-6)).min(1.0 / top));
    let bright = luminance(full);
    let white = ((least - bright) / (1.0 - bright).max(1e-6)).clamp(0.0, 1.0);
    full.map(|c| c + (1.0 - c) * white)
}

/// What a face is filled with, for the shader: its colour in the light, the paper with dark lines on it, or
/// the ground of the window.
fn fill_number(display: DisplayMode) -> f32 {
    match display {
        DisplayMode::Paper => 1.0,
        DisplayMode::HiddenLine => 2.0,
        _ => 0.0,
    }
}

/// The least strength of an edge that has no room between its neighbours. Lines alone have to show the part.
fn least_strength(display: DisplayMode) -> f32 {
    match display {
        DisplayMode::Paper => 0.4,
        DisplayMode::Wireframe | DisplayMode::HiddenLine => 0.6,
        _ => 0.0,
    }
}

/// Share of the colour of a body in its edges.
fn ink_share(display: DisplayMode, theme: &Theme) -> f32 {
    match display {
        // They have been made to be read, see [`line_colour`].
        DisplayMode::Wireframe | DisplayMode::HiddenLine => 1.0,
        DisplayMode::Paper => 0.0,
        // Against a dark background a lighter edge would look like a soft rim.
        _ if theme.light => 0.08,
        _ => 0.03,
    }
}

impl Renderer {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        Self::with_patterns(device, queue, true)
    }

    /// Without patterns every part has one colour, and the graphics card never gets to see their shader.
    pub fn with_patterns(device: &wgpu::Device, queue: &wgpu::Queue, patterns: bool) -> Self {
        let layouts = Layouts::new(device);
        let pipelines = Pipelines::new(device, &layouts, patterns);
        let globals_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shade = Shade::new(device, &layouts, &globals_buf);
        let alignment = usize::try_from(device.limits().min_uniform_buffer_offset_alignment)
            .unwrap_or(256)
            .max(1);
        let stride = std::mem::size_of::<ItemUniform>().div_ceil(alignment) * alignment;
        let (item_buf, item_bg) = make_items(device, &layouts.item, 256, stride);
        Self {
            device: device.clone(),
            queue: queue.clone(),
            pipelines,
            globals_buf,
            shade,
            shading: Shading::default(),
            item_layout: layouts.item,
            item_buf,
            item_bg,
            item_capacity: 256,
            stride,
            loose: List::empty(device, "loose lines", wgpu::BufferUsages::VERTEX),
            store: Store::new(device),
            copies: List::empty(device, "elements", wgpu::BufferUsages::VERTEX),
            aids: None,
            cuts: Cuts::new(device),
            parts: Parts::new(device),
            letters: Letters::new(device, layouts.atlas),
            hovered: None,
            skin: None,
            targets: None,
            generation: 0,
            calls: Cell::new(0),
        }
    }

    /// What is under the pointer besides elements ([`RenderView::hovered`]): a small part or an aid.
    pub fn set_hovered(&mut self, target: Option<Target>) {
        self.hovered = target;
    }

    /// The foam as it is now, or none and nothing left of it.
    pub fn set_foam(&mut self, foam: Option<&mut Foam>) {
        match foam {
            Some(foam) => self.follow_foam(foam, pipelines::FOAM),
            None => self.skin = None,
        }
    }

    /// How much is done for the look of shaded pictures. At first everything.
    pub fn set_shading(&mut self, shading: Shading) {
        self.shading = shading;
    }

    /// The fonts for the lettering in the picture. Without this call it is egui's own.
    pub fn set_fonts(&mut self, fonts: FontDefinitions) {
        self.letters.set_fonts(fonts);
    }

    /// Changes whenever the resolved texture is replaced; egui must then re-register it.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// The finished picture of the last [`render`](Self::render).
    pub fn view(&self) -> Option<&wgpu::TextureView> {
        self.targets.as_ref().map(|t| &t.resolve_view)
    }

    /// How many calls the last picture took on the graphics card, without the few for the picture as a whole.
    pub fn calls(&self) -> u32 {
        self.calls.get()
    }

    fn one(&self) {
        self.calls.set(self.calls.get() + 1);
    }

    fn ensure_targets(&mut self, size: [u32; 2]) {
        if self.targets.as_ref().is_some_and(|t| t.size == size) {
            return;
        }
        let extent = wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        };
        let make = |label: &str, format, samples, usage, views: &'static [wgpu::TextureFormat]| {
            self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: extent,
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: views,
            })
        };
        let msaa = make(
            "viewport msaa",
            COLOR_FORMAT,
            SAMPLES,
            wgpu::TextureUsages::RENDER_ATTACHMENT,
            &[],
        );
        let depth = make(
            "viewport depth",
            DEPTH_FORMAT,
            SAMPLES,
            wgpu::TextureUsages::RENDER_ATTACHMENT,
            &[],
        );
        let resolve = make(
            "viewport picture",
            COLOR_FORMAT,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            &[wgpu::TextureFormat::Rgba8Unorm],
        );
        self.targets = Some(Targets {
            size,
            msaa: msaa.create_view(&Default::default()),
            depth: depth.create_view(&Default::default()),
            resolve_view: resolve.create_view(&wgpu::TextureViewDescriptor {
                format: Some(wgpu::TextureFormat::Rgba8Unorm),
                ..Default::default()
            }),
            resolve_target: resolve.create_view(&Default::default()),
            resolve,
        });
        self.generation += 1;
    }

    /// Meshes: uploads new ones, drops those no scene holds any more.
    fn follow_meshes(&mut self, scene: &Scene) {
        let (device, queue) = (&self.device, &self.queue);
        self.store.tidy();
        for entry in scene.entries().iter().filter(|e| e.item.visible) {
            self.store.add(device, queue, &entry.item.mesh);
        }
        for placed in scene.shown_parts() {
            self.store.add(device, queue, &placed.part.mesh);
        }
        self.store.write(queue);
    }

    /// Draws the scene and waits until the graphics chip is done with it. Returns the time of both, without
    /// what the chip still had to do before. That holds the caller up, so it is for samples.
    pub fn time(&mut self, scene: &Scene, view: &RenderView<'_>) -> Duration {
        let done = |device: &wgpu::Device| {
            let _ = device.poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(Duration::from_secs(1)),
            });
        };
        done(&self.device);
        let start = Instant::now();
        self.render(scene, view);
        done(&self.device);
        start.elapsed()
    }

    /// Draws the scene. The picture is available from [`view`](Self::view) and
    /// [`read_rgba`](Self::read_rgba).
    pub fn render(&mut self, scene: &Scene, view: &RenderView<'_>) {
        self.calls.set(0);
        let max = self.device.limits().max_texture_dimension_2d;
        let size = [view.size[0].clamp(1, max), view.size[1].clamp(1, max)];
        self.ensure_targets(size);
        self.follow_meshes(scene);

        let camera = view.camera;
        let eye = camera.eye();
        let on_paper = view.theme.on_paper();
        let paper = view.display.on_paper();
        let theme = if paper { &on_paper } else { view.theme };
        let scale = view.pixels_per_point.max(0.5);
        let bounds = self.bounds(scene, camera);
        let look = Look {
            theme,
            display: view.display,
            hovered: view.hovered,
            eye,
            scale,
        };

        let store = &self.store;
        self.cuts.renew(&self.device, &self.queue, scene, |mesh| {
            store.centre(mesh_key(mesh)).unwrap_or_default()
        });
        self.store
            .prepare_edges(&self.device, self.cuts.lines.count / EDGE_CORNERS);
        let wire = view.display == DisplayMode::Wireframe;
        let shaded = view.display.is_shaded();
        let has_edges = !shaded || self.shading.edges;
        let has_dashes = !shaded && !wire && self.shading.hidden;
        if shaded && self.shading.ground && self.shade.renew_floor(&self.device, scene) {
            self.draw_floor(scene, &look);
        }
        let contact = (shaded && self.shading.contact).then_some(size);
        self.shade.prepare(&self.device, &self.globals_buf, contact);

        let store = &self.store;
        let mut draws = self.gather_items(
            scene,
            &look,
            &Sight::new(camera, size).with_rim(RIM * scale),
        );
        let part_look = PartLook {
            hovered: match self.hovered {
                Some(Target::Part(id)) => Some(id),
                _ => None,
            },
            paper: paper.then(|| {
                let [r, g, b, _] = linear(theme.background_top, 1.0);
                [r, g, b]
            }),
            lines: view.display.has_coloured_lines().then_some(theme),
            fill: fill_number(view.display),
            line_width: 0.9 * scale,
            edges_from: if shaded {
                f64::from(12.0 * scale)
            } else {
                f64::from(4.0 * scale)
            },
        };
        self.parts.gather(
            (&self.device, &self.queue),
            (scene, camera, size),
            &part_look,
            |key| store.centre(key),
        );
        // What is the same for all small parts, once for their edges and once for the hidden ones.
        let part_pen = Pen {
            color: linear(theme.edge, 1.0),
            alpha: 1.0,
            width: 1.0,
            steps: PART_STEPS + HALF,
            least: least_strength(view.display),
            through: wire,
        };
        let still_here = moved(DVec3::ZERO);
        let mut part_edges = part_pen.uniform(still_here, 1.0, 1.0);
        let mut part_hidden = part_pen.hidden(still_here, 1.0, 1.0);
        for uniform in [&mut part_edges, &mut part_hidden] {
            uniform.extra[1] = ink_share(view.display, theme);
        }
        let part_slot = draws.slot(part_edges);
        let part_hidden_slot = draws.slot(part_hidden);
        // The faces that the section makes in small parts. A bolt is seen in the timber it goes
        // through, also where nobody drilled a hole.
        let cut_pen = Pen {
            steps: PART_STEPS + CUT_STEPS + HALF,
            least: 0.4,
            ..part_pen
        };
        let of_cuts = moved(self.cuts.origin - eye);
        let cut_slot = draws.copy(cut_pen.uniform(of_cuts, scale, 0.0));
        let cut_fill = draws.slot(ItemUniform {
            model: of_cuts,
            color: [1.0; 4],
            state: [0.0, 0.0, 0.0, PART_STEPS],
            extra: [0.0; 4],
            matter: [0.0; 4],
        });

        let foam = self.skin.as_ref().map(|skin| {
            let ink = if paper {
                linear(theme.edge, 1.0)
            } else {
                let [r, g, b] = line_colour(theme, [0.8, 0.6, 0.25]);
                [r, g, b, 1.0]
            };
            draws.slot(skin.uniform(eye, view.display, ink))
        });

        // Grid, work plane and aids. The first two do not take part in the section.
        let mut loose = Vec::new();
        if view.grid && !paper {
            loose.extend(grid_instances(camera, eye, theme));
        }
        if let Some(plane) = view.work_plane {
            loose.extend(plane_instances(camera, eye, theme, plane));
        }
        let guides = 0..u32::try_from(loose.len()).unwrap_or(0);
        let hovered_aid = match self.hovered {
            Some(Target::Aid(id)) => Some(id),
            _ => None,
        };
        loose.extend(endless_lines(scene, camera, theme, hovered_aid));
        self.loose.write(&self.device, &self.queue, &loose);
        let endless = guides.end.min(self.loose.count)..self.loose.count;
        let guides = 0..guides.end.min(self.loose.count);
        let still = |cut: bool| ItemUniform {
            model: moved(DVec3::ZERO),
            color: [1.0; 4],
            state: [0.0, 0.0, scale, 0.0],
            extra: [0.0, 0.0, on(cut), 0.0],
            matter: [0.0; 4],
        };
        let guide_slot = draws.slot(still(false));
        let endless_slot = draws.slot(still(true));
        let aids = AidLines::renew(self.aids.take(), &self.device, scene, theme);
        aid_draws(&mut draws, scene, &aids, &look, hovered_aid);
        self.aids = Some(aids);

        self.write_items(&draws);
        let floor = self.shade.floor().filter(|floor| {
            // From below, the ground is not in the way.
            shaded && self.shading.ground && eye.z > floor.middle.z
        });
        let shades = (contact.is_some(), floor);
        let mut globals = globals(scene, camera, size, bounds.as_ref(), theme, scale, shades);
        if view.display == DisplayMode::Material {
            globals.viewport[2] = f32::from(self.shading.grain.min(100)) / 100.0;
        }
        let line_advantage = {
            let [_, factor, add, _] = globals.clip;
            let [per_depth, fixed, scale, _] = globals.pixel;
            let [_, _, _, per_millimetre] = globals.right;
            // Twice that of a line.
            let relative = 2.0 * (factor + per_depth * scale);
            let millimetres = 2.0 * (add + fixed * scale);
            (f64::from(relative), f64::from(millimetres * per_millimetre))
        };
        self.queue
            .write_buffer(&self.globals_buf, 0, bytemuck::bytes_of(&globals));
        let clip_size = DVec2::new(f64::from(size[0]), f64::from(size[1]));
        let (view_proj, eye) = (camera.view_proj(clip_size, bounds.as_ref()), camera.eye());
        self.letters.prepare(
            (&self.device, &self.queue),
            scene,
            &Sheet {
                camera,
                size,
                pixels_per_point: scale,
                theme,
            },
            |place| {
                let clip = view_proj * (place - eye).extend(1.0);
                // A little before the line it belongs to.
                let (factor, add) = line_advantage;
                (clip.z / clip.w * (1.0 + factor) + add) as f32
            },
        );

        let Some(targets) = self.targets.as_ref() else {
            return;
        };
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("viewport"),
            });
        let cut_parts = whole(cut_fill, &self.cuts.parts.faces);
        let mut bound = &self.shade.plain;
        if let Some((sheets, with_shade)) = &self.shade.contact {
            self.draw_near(&mut encoder, sheets, &draws, Some(&cut_parts), foam);
            let steps = contact_steps(&self.pipelines);
            sheets.finish(&mut encoder, &self.shade.plain, steps);
            bound = with_shade;
        }
        {
            let mut pass = begin_pass(&mut encoder, targets, theme);
            pass.set_bind_group(0, bound, &[]);
            pass.set_bind_group(1, &self.item_bg, &[0]);
            if theme.background_top != theme.background_bottom {
                pass.set_pipeline(&self.pipelines.background);
                self.one();
                pass.draw(0..3, 0..1);
            }

            let section = scene.section().is_some();
            let ways = &self.pipelines;
            // Solids.
            let faces = if section {
                &ways.faces_cut
            } else {
                &ways.faces
            };
            pass.set_pipeline(&faces.others);
            self.draw_faces(&mut pass, &draws.others);
            pass.set_pipeline(&faces.wood);
            self.draw_faces(&mut pass, &draws.faces);
            if !wire {
                pass.set_pipeline(if section {
                    &ways.parts_cut
                } else {
                    &ways.parts
                });
                self.draw_part_faces(&mut pass);
            }
            pass.set_pipeline(&ways.cuts);
            self.draw_cuts(&mut pass, &draws.cuts);
            if !wire && !self.cuts.parts.faces.is_empty() {
                self.draw_cuts(&mut pass, std::slice::from_ref(&cut_parts));
            }
            self.draw_foam(&mut pass, foam, |skin| {
                let ways = &skin.ways;
                if section || !shaded || skin.holds(eye) {
                    vec![&ways.cut, &ways.inside]
                } else {
                    vec![&ways.solid]
                }
            });
            if let (Some(_), Some((_, shadow))) = (floor, self.shade.floor_sheets()) {
                pass.set_pipeline(&ways.floor);
                pass.set_bind_group(2, shadow, &[]);
                self.one();
                pass.draw(0..6, 0..1);
            }

            // Lines. The guides go first so that edges and accents draw over them.
            let lines = ways.lines.usual(wire);
            pass.set_pipeline(lines);
            for (slot, range) in [(guide_slot, guides), (endless_slot, endless)] {
                self.draw_list(&mut pass, &self.loose, &[whole(slot, &range)]);
            }
            if let Some(aids) = &self.aids {
                self.draw_list(&mut pass, &aids.list, &draws.aids);
            }
            pass.set_pipeline(&ways.edges.hidden);
            self.draw_edges(&mut pass, &draws.behind);
            if has_dashes {
                pass.set_pipeline(&ways.edges.hidden);
                self.draw_edges(&mut pass, &draws.hidden);
                pass.set_pipeline(&ways.part_edges.hidden);
                self.draw_part_edges(&mut pass, part_hidden_slot);
            }
            if has_edges {
                pass.set_pipeline(ways.part_edges.usual(wire));
                self.draw_part_edges(&mut pass, part_slot);
            }
            let edges = ways.edges.usual(wire);
            pass.set_pipeline(edges);
            self.draw_edges(&mut pass, &draws.edges);
            self.draw_cut_lines(&mut pass, &draws.cut_lines);
            let of_parts = whole(cut_slot, &self.cuts.parts.lines);
            self.draw_cut_lines(&mut pass, &[of_parts]);

            // Ghosts, the farthest first.
            pass.set_pipeline(&ways.ghosts);
            self.draw_faces(&mut pass, &draws.ghosts);
            pass.set_pipeline(&ways.ghost_cuts);
            self.draw_cuts(&mut pass, &draws.ghost_cuts);
            pass.set_pipeline(edges);
            self.draw_edges(&mut pass, &draws.ghost_edges);
            self.draw_edges(&mut pass, &draws.accents);
            self.letters.draw(&mut pass, &ways.letters);
        }
        self.queue.submit([encoder.finish()]);
    }

    /// Draws depths and normals of the solids into a small picture; with parts also the small ones.
    fn draw_near(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        sheets: &Sheets,
        draws: &Draws,
        parts: Option<&Draw>,
        foam: Option<usize>,
    ) {
        let ways = &self.pipelines.near;
        let mut pass = sheets.begin(encoder);
        pass.set_bind_group(0, &self.shade.plain, &[]);
        pass.set_bind_group(1, &self.item_bg, &[0]);
        pass.set_pipeline(&ways.faces);
        self.draw_faces(&mut pass, &draws.others);
        self.draw_faces(&mut pass, &draws.faces);
        if parts.is_some() {
            pass.set_pipeline(&ways.parts);
            self.draw_part_faces(&mut pass);
        }
        pass.set_pipeline(&ways.cuts);
        self.draw_cuts(&mut pass, &draws.cuts);
        self.draw_cuts(&mut pass, parts.map_or(&[], std::slice::from_ref));
        self.draw_foam(&mut pass, foam, |skin| vec![&skin.ways.near]);
    }

    /// Takes the picture of the model from below that its shadow on the ground is made of.
    fn draw_floor(&mut self, scene: &Scene, look: &Look<'_>) {
        let Some(floor) = self.shade.floor() else {
            return;
        };
        let camera = floor.camera();
        let bounds = scene.bounds();
        let look = Look {
            eye: camera.eye(),
            ..*look
        };
        let size = [FLOOR_SIDE; 2];
        let draws = self.gather_items(scene, &look, &Sight::new(&camera, size).with_rim(RIM));
        self.write_items(&draws);
        let shades = (false, Some(floor));
        let globals = globals(
            scene,
            &camera,
            size,
            bounds.as_ref(),
            look.theme,
            1.0,
            shades,
        );
        self.queue
            .write_buffer(&self.globals_buf, 0, bytemuck::bytes_of(&globals));
        let Some((sheets, _)) = self.shade.floor_sheets() else {
            return;
        };
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("shadow on the ground"),
            });
        self.draw_near(&mut encoder, sheets, &draws, None, None);
        let steps = floor_steps(&self.pipelines);
        sheets.finish(&mut encoder, &self.shade.plain, steps);
        // On its own, because the picture writes other numbers into the same buffers.
        self.queue.submit([encoder.finish()]);
    }

    /// The box that the depth range of a parallel view has to hold.
    fn bounds(&self, scene: &Scene, camera: &Camera) -> Option<Aabb> {
        let endless = scene
            .aids()
            .any(|aid| aid.visible && matches!(aid.shape, AidShape::Endless { .. }));
        let far = DVec3::splat(camera.distance * 30.0);
        let around = endless.then_some(Aabb {
            min: camera.target - far,
            max: camera.target + far,
        });
        let foam = self.skin.as_ref().and_then(|skin| skin.bounds);
        let boxes = scene.extent().into_iter().chain(around).chain(foam);
        boxes.reduce(|all, one| all.union(&one))
    }

    /// The draw calls for the elements in the picture with their cut faces.
    fn gather_items(&self, scene: &Scene, look: &Look<'_>, sight: &Sight) -> Draws {
        let theme = look.theme;
        let scale = look.scale;
        let wire = look.display == DisplayMode::Wireframe;
        let paper = look.display.on_paper();
        let shaded = look.display.is_shaded();
        let has_edges = !shaded || self.shading.edges;
        let has_dashes = !shaded && !wire && self.shading.hidden;
        let cut = on(scene.section().is_some());
        let [paper_r, paper_g, paper_b, _] = linear(theme.background_top, 1.0);
        let mut draws = Draws::default();
        // What is near comes first and spares the rest: hidden faces cost nothing but their depth.
        let (mut fronts, mut ghosts) = (Vec::new(), Vec::new());
        let some = scene.entries().len();
        let (mut faces, mut edges) = (Row::with_capacity(some), Row::with_capacity(some));
        let mut hidden = Row::new();
        let (mut behind, mut accents) = (Row::new(), Row::new());
        let (mut ghost_faces, mut ghost_edges) = (Row::new(), Row::new());
        let visible = || {
            let entries = scene.entries().iter().zip(scene.ranks());
            entries.filter(|(entry, _)| entry.item.visible)
        };
        let selected = visible().filter(|(entry, _)| entry.item.selected).count();
        // Neighbours mostly have the same colour, and making light of one takes longer than all the rest.
        let mut last = None;
        let mut colour_of = |own: [f32; 3]| match last {
            Some((of, colour)) if of == own => colour,
            _ => {
                let mut colour = linear_f(own);
                if look.display.has_coloured_lines() {
                    colour = line_colour(theme, colour);
                }
                last = Some((own, colour));
                colour
            }
        };
        for (entry, rank) in visible() {
            let item = &entry.item;
            let rank = f32::from(*rank);
            let mesh = mesh_key(&item.mesh);
            let Some(centre) = self.store.centre(mesh) else {
                continue;
            };
            if let (Some(section), Some(local)) = (scene.section(), entry.local_bounds())
                && section.hides(&world_corners(local, &item.frame))
            {
                continue;
            }
            if let Some(bounds) = entry.world_bounds()
                && sight
                    .sees(bounds.centre(), bounds.size().length() * 0.5)
                    .is_none()
            {
                continue;
            }
            let model = item_model(entry, centre, look.eye);
            let hovered = look.hovered == Some(item.id);
            let [r, g, b] = match look.display {
                DisplayMode::Paper => [paper_r, paper_g, paper_b],
                DisplayMode::Material => colour_of(item.color),
                DisplayMode::Colour | DisplayMode::Wireframe | DisplayMode::HiddenLine => {
                    colour_of(item.shown_color())
                }
            };
            // What one sees through has no pattern of its own.
            let kind = if item.ghost {
                0.0
            } else {
                let axes = entry
                    .local_bounds()
                    .filter(|_| item.material.lies_in_body())
                    .map_or(0.0, |b| {
                        matter::axes_of(item.material, b.size(), &item.frame)
                    });
                kind_number(item.material) + 32.0 * axes
            };
            let state = [on(item.selected), on(hovered), kind, rank];
            let highlight = highlight_number(item.highlight);
            let made = self.cuts.items.get(&item.id).cloned().unwrap_or_default();
            if !wire {
                let alpha = if item.ghost { 0.22 } else { 1.0 };
                let own = ItemUniform {
                    model,
                    color: [r, g, b, alpha],
                    state,
                    extra: [highlight, fill_number(look.display), cut, 0.0],
                    matter: trunk_of(entry, centre),
                };
                if item.ghost {
                    let bounds = entry.world_bounds();
                    let far = bounds.map_or(0.0, |b| b.centre().distance_squared(look.eye));
                    ghosts.push((far, ghost_faces.len()));
                    ghost_faces.push((mesh, own));
                } else {
                    let near = entry.world_bounds().map_or(0.0, |b| {
                        (look.eye - look.eye.clamp(b.min, b.max)).length_squared()
                    });
                    fronts.push((near, faces.len(), matter::is_wood(item.material)));
                    faces.push((mesh, own));
                }
                if !made.faces.is_empty() {
                    let cut = whole(draws.slot(own), &made.faces);
                    if item.ghost {
                        draws.ghost_cuts.push(cut);
                    } else {
                        draws.cuts.push(cut);
                    }
                }
            }
            let pen = Pen {
                color: ink(theme, [r, g, b], ink_share(look.display, theme)),
                alpha: if item.ghost { 0.35 } else { 1.0 },
                width: if shaded { 1.0 } else { 1.25 },
                steps: rank + HALF,
                least: least_strength(look.display),
                through: wire || item.ghost,
            };
            if has_edges {
                let row = if item.ghost {
                    &mut ghost_edges
                } else {
                    &mut edges
                };
                row.push((mesh, pen.uniform(model, scale, cut)));
            }
            if has_dashes && !item.ghost {
                hidden.push((mesh, pen.hidden(model, scale, cut)));
            }
            if !made.lines.is_empty() {
                let around = Pen {
                    width: 1.5,
                    steps: rank + CUT_STEPS + HALF,
                    least: pen.least.max(0.4),
                    ..pen
                };
                let slot = draws.copy(around.uniform(model, scale, 0.0));
                draws.cut_lines.push(whole(slot, &made.lines));
            }
            let accent = if item.selected {
                Some(theme.selection)
            } else if hovered {
                Some(theme.hover)
            } else {
                item.highlight.map(|kind| highlight_color(theme, kind))
            };
            if let Some(accent) = accent {
                let around = Pen {
                    color: linear(accent, 1.0),
                    alpha: 1.0,
                    width: 2.2,
                    steps: rank + ACCENT_STEPS,
                    least: 0.7,
                    through: wire,
                };
                accents.push((mesh, around.uniform(model, scale, cut)));
                if item.selected && !wire && !paper && selected <= SEEN_THROUGH {
                    let faint = Pen {
                        alpha: 0.8,
                        width: 1.6,
                        steps: rank + HALF,
                        ..around
                    };
                    behind.push((mesh, faint.behind(model, scale, cut)));
                }
            }
        }
        ghosts.sort_by(|a: &(f64, usize), b| b.0.total_cmp(&a.0));
        fronts.sort_by(|a: &(f64, usize, bool), b| a.0.total_cmp(&b.0));
        let of = |wood: bool| {
            let those = fronts
                .iter()
                .filter(move |(_, _, is_wood)| *is_wood == wood);
            those.filter_map(|(_, at, _)| faces.get(*at))
        };
        draws.others = draws.batches(of(false));
        draws.faces = draws.batches(of(true));
        draws.ghosts = draws.batches(ghosts.iter().filter_map(|(_, at)| ghost_faces.get(*at)));
        draws.edges = draws.batches(&edges);
        draws.hidden = draws.batches(&hidden);
        draws.behind = draws.batches(&behind);
        draws.ghost_edges = draws.batches(&ghost_edges);
        draws.accents = draws.batches(&accents);
        draws
    }

    fn write_items(&mut self, draws: &Draws) {
        self.copies.write(&self.device, &self.queue, &draws.copies);
        let uniforms = &draws.uniforms;
        self.ensure_item_capacity(uniforms.len());
        let mut bytes = vec![0u8; uniforms.len().min(self.item_capacity) * self.stride];
        for (chunk, u) in bytes.chunks_exact_mut(self.stride).zip(uniforms) {
            let src = bytemuck::bytes_of(u);
            if let Some(dst) = chunk.get_mut(..src.len()) {
                dst.copy_from_slice(src);
            }
        }
        self.queue.write_buffer(&self.item_buf, 0, &bytes);
    }

    /// Chooses the uniform of a draw call. False if there is none or nothing to draw.
    fn choose(&self, pass: &mut wgpu::RenderPass<'_>, draw: &Draw) -> bool {
        let Ok(offset) = u32::try_from(draw.slot * self.stride) else {
            return false;
        };
        if draw.range.is_empty() || draw.slot >= self.item_capacity {
            return false;
        }
        pass.set_bind_group(1, &self.item_bg, &[offset]);
        true
    }

    /// Those of which the data is on the card: all, or none if they are more than it takes.
    fn there<'a>(&self, batches: &'a [Batch]) -> impl Iterator<Item = &'a Batch> {
        let count = self.copies.count;
        batches
            .iter()
            .filter(move |batch| batch.copies.end <= count)
    }

    fn draw_faces(&self, pass: &mut wgpu::RenderPass<'_>, batches: &[Batch]) {
        let mut bound = Bound::default();
        pass.set_vertex_buffer(1, self.copies.buffer.slice(..));
        for batch in self.there(batches) {
            let copies = batch.copies.clone();
            if self.store.draw_faces(pass, &mut bound, batch.mesh, copies) {
                self.one();
            }
        }
    }

    fn draw_edges(&self, pass: &mut wgpu::RenderPass<'_>, batches: &[Batch]) {
        let mut bound = Bound::default();
        pass.set_vertex_buffer(1, self.copies.buffer.slice(..));
        for batch in self.there(batches) {
            let copies = batch.copies.clone();
            if self.store.draw_edges(pass, &mut bound, batch.mesh, copies) {
                self.one();
            }
        }
    }

    /// The outlines of what the section cuts. The slot is the number of a copy here.
    fn draw_cut_lines(&self, pass: &mut wgpu::RenderPass<'_>, draws: &[Draw]) {
        pass.set_vertex_buffer(0, self.cuts.lines.buffer.slice(..));
        pass.set_vertex_buffer(1, self.copies.buffer.slice(..));
        self.store.bind_edge_indices(pass);
        for draw in draws {
            let slot = u32::try_from(draw.slot).unwrap_or(u32::MAX);
            if slot >= self.copies.count {
                continue;
            }
            let first = draw.range.start.saturating_mul(EDGE_CORNERS);
            let count = draw.range.len().try_into().unwrap_or(0);
            if self.store.draw_strips(pass, first, count, slot..slot + 1) {
                self.one();
            }
        }
    }

    /// Draws lines of one list.
    fn draw_list(&self, pass: &mut wgpu::RenderPass<'_>, list: &List, draws: &[Draw]) {
        pass.set_vertex_buffer(0, list.buffer.slice(..));
        for draw in draws {
            if self.choose(pass, draw) {
                self.one();
                pass.draw(0..LINE, draw.range.clone());
            }
        }
    }

    fn draw_cuts(&self, pass: &mut wgpu::RenderPass<'_>, draws: &[Draw]) {
        pass.set_vertex_buffer(0, self.cuts.faces.buffer.slice(..));
        for draw in draws {
            if self.choose(pass, draw) {
                self.one();
                pass.draw(draw.range.clone(), 0..1);
            }
        }
    }

    fn draw_foam(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        slot: Option<usize>,
        ways: impl Fn(&Skin) -> Vec<&wgpu::RenderPipeline>,
    ) {
        if let (Some(slot), Some(skin)) = (slot, &self.skin)
            && self.choose(pass, &whole(slot, &(0..1)))
        {
            for way in ways(skin) {
                pass.set_pipeline(way);
                skin.draw(pass, || self.one());
            }
        }
    }

    fn draw_part_faces(&self, pass: &mut wgpu::RenderPass<'_>) {
        let mut bound = Bound::default();
        pass.set_vertex_buffer(1, self.parts.instances.buffer.slice(..));
        for batch in &self.parts.batches {
            let copies = batch.all.clone();
            if self.store.draw_faces(pass, &mut bound, batch.mesh, copies) {
                self.one();
            }
        }
    }

    fn draw_part_edges(&self, pass: &mut wgpu::RenderPass<'_>, slot: usize) {
        if !self.choose(pass, &whole(slot, &(0..1))) {
            return;
        }
        let mut bound = Bound::default();
        pass.set_vertex_buffer(1, self.parts.instances.buffer.slice(..));
        for batch in &self.parts.batches {
            let copies = batch.with_edges.clone();
            if self.store.draw_edges(pass, &mut bound, batch.mesh, copies) {
                self.one();
            }
        }
    }

    fn ensure_item_capacity(&mut self, needed: usize) {
        let limit = usize::try_from(self.device.limits().max_buffer_size).unwrap_or(usize::MAX);
        let needed = needed.min(limit / self.stride);
        if needed <= self.item_capacity {
            return;
        }
        self.item_capacity = needed.next_power_of_two().min(limit / self.stride);
        let (buf, bg) = make_items(
            &self.device,
            &self.item_layout,
            self.item_capacity,
            self.stride,
        );
        self.item_buf = buf;
        self.item_bg = bg;
    }

    /// Reads the last picture back as tightly packed RGBA bytes (sRGB encoded) with its size.
    pub fn read_rgba(&self) -> Result<(Vec<u8>, [u32; 2]), GpuError> {
        let targets = self
            .targets
            .as_ref()
            .ok_or_else(|| GpuError::Readback("nothing rendered yet".into()))?;
        let [w, h] = targets.size;
        let row = w as usize * 4;
        let padded = row.div_ceil(256) * 256;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: (padded * h as usize) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("readback"),
            });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &targets.resolve,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(u32::try_from(padded).unwrap_or(0)),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| GpuError::Readback(e.to_string()))?;
        rx.recv()
            .map_err(|e| GpuError::Readback(e.to_string()))?
            .map_err(|e| GpuError::Readback(e.to_string()))?;
        let mapped = buffer
            .slice(..)
            .get_mapped_range()
            .map_err(|e| GpuError::Readback(e.to_string()))?;
        let mut out = Vec::with_capacity(row * h as usize);
        for chunk in mapped.chunks(padded) {
            if let Some(line) = chunk.get(..row) {
                out.extend_from_slice(line);
            }
        }
        drop(mapped);
        buffer.unmap();
        Ok((out, [w, h]))
    }
}

fn whole(slot: usize, range: &Range<u32>) -> Draw {
    Draw {
        slot,
        range: range.clone(),
    }
}

/// The aids with ends: all of them, then the selected and the hovered ones again and wider.
fn aid_draws(
    draws: &mut Draws,
    scene: &Scene,
    aids: &AidLines,
    look: &Look<'_>,
    hovered: Option<u64>,
) {
    let model = moved(aids.origin - look.eye);
    let mut add = |color: Option<Rgb>, width: f32, ranges: &[Range<u32>]| {
        if ranges.is_empty() {
            return;
        }
        let slot = draws.slot(ItemUniform {
            model,
            color: color.map_or([1.0; 4], |rgb| linear(rgb, 1.0)),
            state: [0.0, 0.0, width * look.scale, 0.0],
            extra: [0.0, on(color.is_some()), 1.0, 0.0],
            matter: [0.0; 4],
        });
        let of_list = ranges.iter().map(|range| whole(slot, range));
        draws.aids.extend(of_list);
    };
    let theme = look.theme;
    if aids.list.count > 0 {
        add(None, 1.0, std::slice::from_ref(&(0..aids.list.count)));
        add(
            Some(theme.selection),
            1.8,
            &aids.of(scene, |aid| aid.selected),
        );
        if hovered.is_some() {
            let under = aids.of(scene, |aid| Some(aid.id) == hovered && !aid.selected);
            add(Some(theme.hover), 1.8, &under);
        }
    }
}

fn globals(
    scene: &Scene,
    camera: &Camera,
    size: [u32; 2],
    bounds: Option<&Aabb>,
    theme: &Theme,
    scale: f32,
    (shaded, floor): (bool, Option<Floor>),
) -> Globals {
    let size_f = DVec2::new(f64::from(size[0]), f64::from(size[1]));
    let (near, far) = camera.depth_range(bounds);
    let persp = camera.projection == Projection::Perspective;
    let (bias_mul, bias_add, near_w) = if persp {
        // As many millimetres at the target from every distance that the shape of the view asks for.
        let share = camera.span() / camera.distance;
        ((3e-4 * share) as f32, 0.0f32, near as f32)
    } else {
        (0.0, (camera.span() * 2.5e-4) as f32, 0.0)
    };
    // In a parallel view the depth value grows evenly.
    let per_millimetre = if persp {
        0.0
    } else {
        ((far - near).max(1e-6)).recip() as f32
    };
    let (f, r, u) = (camera.forward(), camera.right(), camera.up());
    let v3 = |v: DVec3, w: f32| [v.x as f32, v.y as f32, v.z as f32, w];
    // The lamps turn with the view about the vertical, so the left of two walls is always the brighter
    // one, and what looks up is bright from every side. They do not follow when the view tilts.
    let to_viewer = r.cross(DVec3::Z);
    let lamp = (DVec3::Z * 0.70 + to_viewer * 0.45 - r * 0.55).normalize_or_zero();
    let weak = (DVec3::Z * 0.15 + to_viewer * 0.30 + r * 0.95).normalize_or_zero();
    let (sky, ground) = if theme.light {
        ([0.50, 0.52, 0.56, 0.20], [0.23, 0.215, 0.20, 0.66])
    } else {
        ([0.36, 0.38, 0.42, 0.16], [0.15, 0.14, 0.13, 0.60])
    };
    let eye = camera.eye();
    // Without a plane nothing lies beyond it.
    let mut planes = [[0.0, 0.0, 0.0, -1.0]; MOST_PLANES];
    let cutting = scene.section().into_iter().flat_map(|s| s.planes());
    for (slot, (_, plane)) in planes.iter_mut().zip(cutting) {
        *slot = v3(plane.normal(), plane.signed_distance(eye) as f32);
    }
    let pixel = if persp {
        [camera.pixel_size_at_depth(1.0, size_f.y) as f32, 0.0]
    } else {
        [0.0, camera.pixel_size_at_target(size_f.y) as f32]
    };
    let tolerance = (camera.span() * 2e-6).max(2e-3) as f32;
    Globals {
        view_proj: camera.view_proj(size_f, bounds).as_mat4().to_cols_array(),
        viewport: [size[0] as f32, size[1] as f32, 0.0, 0.0],
        light: v3(lamp, if persp { 1.0 } else { 0.0 }),
        fill: v3(weak, camera.distance as f32),
        forward: v3(f, 0.0),
        right: v3(r, per_millimetre),
        up: v3(u, 0.0),
        clip: [near_w, bias_mul, bias_add, 0.0],
        selection: linear(theme.selection, 1.0),
        hover: linear(theme.hover, 1.0),
        sky,
        ground,
        bg_top: linear(theme.background_top, 1.0),
        bg_bottom: linear(theme.background_bottom, 1.0),
        finding: linear(theme.finding, 1.0),
        partner: linear(theme.partner, 1.0),
        cut: linear(theme.cut, 1.0),
        cut_line: linear(theme.cut_line, 1.0),
        pixel: [pixel[0], pixel[1], scale, tolerance],
        eye: v3(eye, on(shaded)),
        floor: floor.map_or([0.0; 4], |f| v3(f.middle - eye, f.half as f32)),
        planes,
    }
}

fn begin_pass<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    targets: &Targets,
    theme: &Theme,
) -> wgpu::RenderPass<'a> {
    // Whatever becomes of the draws, the ground of the window is there and never black.
    let ground = [theme.background_top, theme.background_bottom].map(|rgb| linear(rgb, 1.0));
    let [r, g, b, a] = std::array::from_fn(|i| {
        let [top, bottom] = ground.map(|colour| colour.get(i).copied().unwrap_or(1.0));
        f64::from(top).midpoint(f64::from(bottom))
    });
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("viewport pass"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &targets.msaa,
            depth_slice: None,
            resolve_target: Some(&targets.resolve_target),
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a }),
                store: wgpu::StoreOp::Discard,
            },
        })],
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view: &targets.depth,
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(0.0),
                store: wgpu::StoreOp::Discard,
            }),
            stencil_ops: None,
        }),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

fn make_items(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    capacity: usize,
    stride: usize,
) -> (wgpu::Buffer, wgpu::BindGroup) {
    let buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("item uniforms"),
        size: (capacity * stride) as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("item uniforms"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &buf,
                offset: 0,
                size: wgpu::BufferSize::new(std::mem::size_of::<ItemUniform>() as u64),
            }),
        }],
    });
    (buf, bg)
}
