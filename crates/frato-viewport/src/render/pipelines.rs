//! The ways of drawing, one pipeline each.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use wgpu::VertexStepMode::{Instance, Vertex};

use super::buffers::{
    CutVertex, EdgeInstance, LetterVertex, LineInstance, MeshVertex, PartInstance,
};
use super::shade::{NEAR_FORMAT, ROUGH_FORMAT, SMOOTH_FORMAT};
use super::{COLOR_FORMAT, DEPTH_FORMAT, ItemUniform, SAMPLES};
use crate::foam::FoamVertex;

/// What the depth buffer decides.
#[derive(Clone, Copy)]
enum Depth {
    /// There is no depth buffer.
    None,
    Off,
    Test,
    /// Hides what is drawn later.
    Write,
    /// Only what is hidden.
    Behind,
}

#[derive(Clone, Copy)]
enum Blend {
    Off,
    Alpha,
    Premultiplied,
}

/// Which faces are drawn, as seen from the eye.
#[derive(Clone, Copy)]
enum Sides {
    Both,
    Outside,
    Inside,
}

/// Which patterns the shader has in it, `PATTERNS` there. Small parts and what one sees through have none.
#[derive(Clone, Copy)]
enum Patterns {
    None = 0,
    Wood = 1,
    Others = 2,
}

#[derive(Clone, Copy)]
struct Way<'a> {
    layout: &'a wgpu::PipelineLayout,
    entry: (&'static str, &'static str),
    buffers: &'static [wgpu::VertexBufferLayout<'static>],
    depth: Depth,
    blend: Blend,
    /// Leaves out faces that are seen from inside.
    sides: Sides,
    patterns: Patterns,
    /// What it draws into. The picture itself has several samples for a pixel, all others one.
    target: wgpu::TextureFormat,
}

/// Lines, edges or the edges of small parts in the three ways the depth buffer treats them.
pub(super) struct Lines<T = wgpu::RenderPipeline> {
    pub visible: T,
    pub hidden: T,
    pub all: T,
}

impl Lines {
    /// For a picture with solids, or for one through which everything is seen.
    pub fn usual(&self, see_through: bool) -> &wgpu::RenderPipeline {
        if see_through {
            &self.all
        } else {
            &self.visible
        }
    }
}

/// Faces of what is wood and has a trunk or boards, and of all others.
pub(super) struct Faces<T = wgpu::RenderPipeline> {
    pub wood: T,
    pub others: T,
}

/// Faces, small parts and cut faces for the small picture of depths.
pub(super) struct Near<T = wgpu::RenderPipeline> {
    pub faces: T,
    pub parts: T,
    pub cuts: T,
}

pub(super) struct Pipelines<T = wgpu::RenderPipeline> {
    pub background: T,
    pub faces: Faces<T>,
    pub faces_cut: Faces<T>,
    pub ghosts: T,
    pub cuts: T,
    pub ghost_cuts: T,
    pub parts: T,
    pub parts_cut: T,
    pub lines: Lines<T>,
    pub edges: Lines<T>,
    pub part_edges: Lines<T>,
    pub letters: T,
    pub near: Near<T>,
    /// The two steps from depths to shade, and the two that spread the shadow on the ground.
    pub contact: T,
    pub smooth: T,
    pub spread_across: T,
    pub spread_along: T,
    pub floor: T,
}

pub(super) struct Layouts {
    pub globals: wgpu::BindGroupLayout,
    pub item: wgpu::BindGroupLayout,
    pub atlas: wgpu::BindGroupLayout,
    /// Depths, and what was made of them so far.
    pub near: wgpu::BindGroupLayout,
}

impl Layouts {
    pub fn new(device: &wgpu::Device) -> Self {
        let make = |label: &str, entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(label),
                entries,
            })
        };
        let uniform = |dynamic: bool| wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: dynamic,
                min_binding_size: None,
            },
            count: None,
        };
        let texture = |sample_type| wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let plain = texture(wgpu::TextureSampleType::Float { filterable: false });
        let in_fragments = |types: &[(u32, wgpu::BindingType)]| -> Vec<_> {
            let entry = |(binding, ty): &(u32, wgpu::BindingType)| wgpu::BindGroupLayoutEntry {
                binding: *binding,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: *ty,
                count: None,
            };
            types.iter().map(entry).collect()
        };
        let globals = [vec![uniform(false)], in_fragments(&[(1, plain)])].concat();
        let atlas = [
            (
                0,
                texture(wgpu::TextureSampleType::Float { filterable: true }),
            ),
            (
                1,
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            ),
        ];
        let near = [(0, texture(wgpu::TextureSampleType::Uint)), (1, plain)];
        Self {
            globals: make("globals", &globals),
            item: make("items", &[uniform(true)]),
            atlas: make("atlas", &in_fragments(&atlas)),
            near: make("near", &in_fragments(&near)),
        }
    }
}

static MESH: [wgpu::VertexAttribute; 2] = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3];
static LINE: [wgpu::VertexAttribute; 4] =
    wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4];
static PART: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![
    4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32x4
];
static COPY: [wgpu::VertexAttribute; 8] = wgpu::vertex_attr_array![
    4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32x4, 9 => Float32x4,
    10 => Float32x4, 11 => Float32x4
];
static CUT: [wgpu::VertexAttribute; 4] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Unorm16x4];
static LETTER: [wgpu::VertexAttribute; 3] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Unorm8x4];

const fn layout<T>(
    attributes: &'static [wgpu::VertexAttribute],
    step_mode: wgpu::VertexStepMode,
) -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<T>() as u64,
        step_mode,
        attributes,
    }
}

type Buffers<const N: usize> = [wgpu::VertexBufferLayout<'static>; N];

static MESHES: Buffers<2> = [
    layout::<MeshVertex>(&MESH, Vertex),
    layout::<ItemUniform>(&COPY, Instance),
];
static PARTS: Buffers<2> = [
    layout::<MeshVertex>(&MESH, Vertex),
    layout::<PartInstance>(&PART, Instance),
];
static LINES: Buffers<1> = [layout::<LineInstance>(&LINE, Instance)];
static EDGES: Buffers<2> = [
    layout::<EdgeInstance>(&LINE, Vertex),
    layout::<ItemUniform>(&COPY, Instance),
];
static PART_EDGES: Buffers<2> = [
    layout::<EdgeInstance>(&LINE, Vertex),
    layout::<PartInstance>(&PART, Instance),
];
static CUTS: Buffers<1> = [layout::<CutVertex>(&CUT, Vertex)];
static LETTERS: Buffers<1> = [layout::<LetterVertex>(&LETTER, Vertex)];

const SHADERS: &str = concat!(
    include_str!("../shader.wgsl"),
    include_str!("../chance.wgsl"),
    include_str!("../matter.wgsl"),
    include_str!("../cuts.wgsl"),
    include_str!("../shade.wgsl")
);

/// The same without what things are made of, for a graphics card that refuses it.
const PLAIN_SHADERS: &str = concat!(
    include_str!("../shader.wgsl"),
    include_str!("../chance.wgsl"),
    "fn made_of(color: vec3<f32>, spot: Spot, matter: vec4<f32>, strength: f32) -> vec3<f32> { return color; }\n",
    include_str!("../cuts.wgsl"),
    include_str!("../shade.wgsl")
);

pub(super) const FOAM: &str = include_str!("../foam.wgsl");
static SKIN: [wgpu::VertexAttribute; 3] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Snorm8x4, 2 => Unorm8x4];
static SKINS: Buffers<1> = [layout::<FoamVertex>(&SKIN, Vertex)];

/// The foam and the picture of its depths. Made only when somebody foams.
pub(super) struct FoamWays {
    /// Its outside, whole.
    pub solid: wgpu::RenderPipeline,
    /// Its outside where a section goes through it, and among lines.
    pub cut: wgpu::RenderPipeline,
    /// What one sees from within.
    pub inside: wgpu::RenderPipeline,
    pub near: wgpu::RenderPipeline,
}

impl FoamWays {
    pub fn new(device: &wgpu::Device, layouts: [&wgpu::BindGroupLayout; 2], shader: &str) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("frato foam"),
            source: wgpu::ShaderSource::Wgsl([SHADERS, shader].concat().into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("foam layout"),
            bind_group_layouts: &layouts.map(Some),
            immediate_size: 0,
        });
        let solid = Way {
            layout: &layout,
            entry: ("vs_foam", "fs_foam"),
            buffers: &SKINS,
            depth: Depth::Write,
            blend: Blend::Off,
            sides: Sides::Outside,
            patterns: Patterns::None,
            target: COLOR_FORMAT,
        };
        let cut = Way {
            entry: ("vs_foam", "fs_foam_cut"),
            ..solid
        };
        let inside = Way {
            entry: ("vs_foam_inside", "fs_foam_cut"),
            sides: Sides::Inside,
            ..solid
        };
        let near = Way {
            entry: ("vs_foam", "fs_foam_near"),
            sides: Sides::Both,
            target: NEAR_FORMAT,
            ..solid
        };
        Self {
            solid: pipeline(device, &module, solid),
            cut: pipeline(device, &module, cut),
            inside: pipeline(device, &module, inside),
            near: pipeline(device, &module, near),
        }
    }
}

impl Pipelines {
    /// If Direct3D 12 refuses the patterns, every part has one colour, and the model is still seen. With Vulkan the
    /// device is lost then, without an error here: the application notes the attempt and says no to `patterns` the
    /// next time.
    pub fn new(device: &wgpu::Device, layouts: &Layouts, patterns: bool) -> Self {
        if patterns {
            Self::first_that_works(device, layouts, SHADERS)
        } else {
            Self::from(device, layouts, PLAIN_SHADERS)
        }
    }

    fn first_that_works(device: &wgpu::Device, layouts: &Layouts, shaders: &str) -> Self {
        use wgpu::ErrorFilter::{Internal, OutOfMemory, Validation};
        let scopes = [Internal, OutOfMemory, Validation].map(|kind| device.push_error_scope(kind));
        let made = Self::from(device, layouts, shaders);
        // The last one that was opened is closed first, and all of them have to be. The answers are there at once.
        let errors = scopes.into_iter().rev();
        let errors = errors.map(|scope| pollster::block_on(scope.pop()));
        if errors.fold(false, |any, error| any | error.is_some()) {
            return Self::from(device, layouts, PLAIN_SHADERS);
        }
        made
    }

    fn from(device: &wgpu::Device, layouts: &Layouts, shaders: &str) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("frato viewport"),
            source: wgpu::ShaderSource::Wgsl(shaders.into()),
        });
        let arrange = |groups: &[Option<&wgpu::BindGroupLayout>]| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("viewport layout"),
                bind_group_layouts: groups,
                immediate_size: 0,
            })
        };
        let usual = arrange(&[Some(&layouts.globals), Some(&layouts.item)]);
        let lettered = arrange(&[
            Some(&layouts.globals),
            Some(&layouts.item),
            Some(&layouts.atlas),
        ]);
        let shading = arrange(&[Some(&layouts.globals), Some(&layouts.near)]);
        let layouts = [&usual, &lettered, &shading];
        let mut ways = Vec::new();
        Pipelines::of(layouts, |way| ways.push(way));
        let mut made = side_by_side(&ways, |way| pipeline(device, &module, *way)).into_iter();
        // What a thread could not make is made here, so that the error is one of this thread.
        Self::of(layouts, |way| {
            let made = made.next().flatten();
            made.unwrap_or_else(|| pipeline(device, &module, way))
        })
    }
}

impl<T> Pipelines<T> {
    /// All of them, each from what `make` gives for its way of drawing, always in the same order.
    fn of<'a>(
        [usual, lettered, shading]: [&'a wgpu::PipelineLayout; 3],
        mut make: impl FnMut(Way<'a>) -> T,
    ) -> Self {
        let faces = Way {
            layout: usual,
            entry: ("vs_face", "fs_face"),
            buffers: &MESHES,
            depth: Depth::Write,
            blend: Blend::Off,
            sides: Sides::Both,
            patterns: Patterns::None,
            target: COLOR_FORMAT,
        };
        let cuts = Way {
            entry: ("vs_cut", "fs_cut"),
            buffers: &CUTS,
            ..faces
        };
        let whole = |entry, target| Way {
            layout: shading,
            entry: ("vs_whole", entry),
            buffers: &[],
            depth: Depth::None,
            target,
            ..faces
        };
        // The longest first: on Direct3D 12 it takes about as long as all others side by side.
        let mut solid = |entry| {
            let mut way = |patterns| {
                make(Way {
                    entry: ("vs_face", entry),
                    patterns,
                    ..faces
                })
            };
            Faces {
                wood: way(Patterns::Wood),
                others: way(Patterns::Others),
            }
        };
        let [whole_faces, cut_faces] = [solid("fs_face"), solid("fs_face_cut")];
        let mut lines = |entry, buffers| {
            let mut way = |depth| {
                make(Way {
                    entry: (entry, "fs_line"),
                    buffers,
                    depth,
                    blend: Blend::Alpha,
                    ..faces
                })
            };
            Lines {
                visible: way(Depth::Test),
                hidden: way(Depth::Behind),
                all: way(Depth::Off),
            }
        };
        let [plain, moved, small] = [
            lines("vs_line", &LINES[..]),
            lines("vs_edge", &EDGES),
            lines("vs_part_edge", &PART_EDGES),
        ];
        Self {
            background: make(Way {
                entry: ("vs_bg", "fs_bg"),
                buffers: &[],
                depth: Depth::Off,
                ..faces
            }),
            faces: whole_faces,
            faces_cut: cut_faces,
            ghosts: make(Way {
                entry: ("vs_face", "fs_face_cut"),
                depth: Depth::Test,
                blend: Blend::Alpha,
                sides: Sides::Outside,
                ..faces
            }),
            cuts: make(cuts),
            ghost_cuts: make(Way {
                depth: Depth::Test,
                blend: Blend::Alpha,
                ..cuts
            }),
            parts: make(Way {
                entry: ("vs_part", "fs_face"),
                buffers: &PARTS,
                ..faces
            }),
            parts_cut: make(Way {
                entry: ("vs_part", "fs_face_cut"),
                buffers: &PARTS,
                ..faces
            }),
            lines: plain,
            edges: moved,
            part_edges: small,
            letters: make(Way {
                layout: lettered,
                entry: ("vs_letter", "fs_letter"),
                buffers: &LETTERS,
                depth: Depth::Test,
                blend: Blend::Premultiplied,
                ..faces
            }),
            floor: make(Way {
                layout: lettered,
                entry: ("vs_floor", "fs_floor"),
                buffers: &[],
                depth: Depth::Test,
                blend: Blend::Alpha,
                ..faces
            }),
            near: Near {
                faces: make(Way {
                    entry: ("vs_face", "fs_near"),
                    target: NEAR_FORMAT,
                    ..faces
                }),
                parts: make(Way {
                    entry: ("vs_part", "fs_near"),
                    buffers: &PARTS,
                    target: NEAR_FORMAT,
                    ..faces
                }),
                cuts: make(Way {
                    entry: ("vs_cut", "fs_near_cut"),
                    target: NEAR_FORMAT,
                    ..cuts
                }),
            },
            contact: make(whole("fs_contact", ROUGH_FORMAT)),
            smooth: make(whole("fs_smooth", SMOOTH_FORMAT)),
            spread_across: make(whole("fs_spread_across", SMOOTH_FORMAT)),
            spread_along: make(whole("fs_spread_along", SMOOTH_FORMAT)),
        }
    }
}

/// Works out the answer for each of `all`, on several threads. One that a thread broke down on is missing.
fn side_by_side<T: Sync, R: Send + Sync>(
    all: &[T],
    work: impl Fn(&T) -> R + Sync,
) -> Vec<Option<R>> {
    let made: Vec<(&T, OnceLock<R>)> = all.iter().map(|one| (one, OnceLock::new())).collect();
    let next = AtomicUsize::new(0);
    let worker = || {
        while let index = next.fetch_add(1, Ordering::Relaxed)
            && let Some((one, slot)) = made.get(index)
        {
            slot.get_or_init(|| work(one));
        }
    };
    let threads = thread::available_parallelism().map_or(1, usize::from);
    thread::scope(|scope| {
        let helpers: Vec<_> = (1..threads.min(8))
            .map_while(|number| {
                let name = format!("frato-pipelines-{number}");
                thread::Builder::new()
                    .name(name)
                    .spawn_scoped(scope, worker)
                    .ok()
            })
            .collect();
        worker();
        for helper in helpers {
            // Asked, or the scope would break down with it.
            let _ = helper.join();
        }
    });
    made.into_iter()
        .map(|(_, slot)| slot.into_inner())
        .collect()
}

fn pipeline(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    way: Way<'_>,
) -> wgpu::RenderPipeline {
    use wgpu::CompareFunction::{Always, GreaterEqual, Less};
    // Depth is reversed: larger is nearer.
    let (compare, write) = match way.depth {
        Depth::None | Depth::Off => (Always, false),
        Depth::Test => (GreaterEqual, false),
        Depth::Write => (GreaterEqual, true),
        Depth::Behind => (Less, false),
    };
    let blend = match way.blend {
        Blend::Off => None,
        Blend::Alpha => Some(wgpu::BlendState::ALPHA_BLENDING),
        Blend::Premultiplied => Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
    };
    let buffers: Vec<Option<wgpu::VertexBufferLayout<'_>>> =
        way.buffers.iter().cloned().map(Some).collect();
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(way.entry.0),
        layout: Some(way.layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some(way.entry.0),
            compilation_options: Default::default(),
            buffers: &buffers,
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(way.entry.1),
            compilation_options: wgpu::PipelineCompilationOptions {
                constants: &[("PATTERNS", f64::from(way.patterns as u8))],
                ..Default::default()
            },
            targets: &[Some(wgpu::ColorTargetState {
                format: way.target,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: match way.sides {
                Sides::Both => None,
                Sides::Outside => Some(wgpu::Face::Back),
                Sides::Inside => Some(wgpu::Face::Front),
            },
            ..Default::default()
        },
        depth_stencil: (!matches!(way.depth, Depth::None)).then(|| wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(write),
            depth_compare: Some(compare),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: if way.target == COLOR_FORMAT {
                SAMPLES
            } else {
                1
            },
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        multiview_mask: None,
        cache: None,
    })
}

#[cfg(test)]
mod tests {
    use super::{FOAM, Layouts, Pipelines, SHADERS};
    use crate::gpu::GpuContext;

    /// A card that refuses the patterns: here a word that no shader knows stands in them. Without the second try
    /// the error is nobody's, and wgpu ends the program.
    #[test]
    fn a_card_that_refuses_the_patterns_still_draws() {
        let device = GpuContext::headless().unwrap().device;
        let layouts = Layouts::new(&device);
        let broken = SHADERS.replace("fn made_of(", "fn made_of(no such thing");
        assert_ne!(broken, SHADERS);
        // The patterns themselves must not need the second try, which would hide it.
        for shaders in [SHADERS, super::PLAIN_SHADERS] {
            let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
            let _ = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: None,
                source: wgpu::ShaderSource::Wgsl(shaders.into()),
            });
            let error = pollster::block_on(scope.pop());
            assert!(error.is_none(), "{}", error.unwrap());
        }
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        Pipelines::first_that_works(&device, &layouts, &broken);
        assert!(pollster::block_on(scope.pop()).is_none());
    }

    /// Why stands in `shader.wgsl`, at the corners. No picture shows it: the cards here draw both.
    #[test]
    fn no_shader_works_out_an_index() {
        for (number, line) in (1..).zip(SHADERS.lines().chain(FOAM.lines())) {
            let code = line.split("//").next().unwrap_or_default();
            for index in code.split('[').skip(1) {
                let index = index.split(']').next().unwrap_or_default();
                let is_fixed = !index.is_empty() && index.bytes().all(|b| b.is_ascii_digit());
                assert!(is_fixed, "line {number}: {line}");
            }
        }
    }
}
