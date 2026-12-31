// FratoCAD viewport shaders. All positions are relative to the eye (computed in f64 on the CPU).
// Depth is reversed (1 near, 0 far) for precision.

struct Globals {
    view_proj: mat4x4<f32>,
    viewport: vec4<f32>,   // width, height; z strength of the patterns, 0 to 1
    light: vec4<f32>,      // world direction towards the lamp; w = 1 perspective, 0 parallel
    fill: vec4<f32>,       // the same for the weak one; w: from the eye to the place it looks at
    forward: vec4<f32>,    // view direction
    right: vec4<f32>,      // to the right in the picture; w: depth value per millimetre in a parallel view
    up: vec4<f32>,
    clip: vec4<f32>,       // near w, advantage of lines per millimetre of depth and in millimetres
    selection: vec4<f32>,
    hover: vec4<f32>,
    sky: vec4<f32>,        // light from above; w strength of the weak lamp
    ground: vec4<f32>,     // light from below; w strength of the lamp
    bg_top: vec4<f32>,
    bg_bottom: vec4<f32>,
    finding: vec4<f32>,
    partner: vec4<f32>,
    cut: vec4<f32>,        // mixed into the colour of a material where the section fills it
    cut_line: vec4<f32>,   // the same for the lines there
    pixel: vec4<f32>,      // world size of a pixel: x per unit of depth, y fixed; z pixels per point; w tolerance of the section
    eye: vec4<f32>,        // its place in the world; w 1: `shade_tex` holds the shade of this picture
    floor: vec4<f32>,      // middle of the shadow on the ground, w half its side
    planes: array<vec4<f32>, 6>, // of the section: dot(xyz, p) + w > 0 is taken away
};

struct Item {
    model: mat4x4<f32>,
    color: vec4<f32>,      // face colour or line colour
    state: vec4<f32>,      // faces: x selected, y hovered, z kind of matter, w steps before others in the same plane
                           // lines: z width; edges also: x 1: those at the back, too, y the least
                           // strength for want of room, w steps
    extra: vec4<f32>,      // x highlight (1 finding, 2 partner, 3 preview), y faces: 0 in the light, 1 paper, 2 the
                           // ground of the window; for lines 1: colour as it is, for the edges of small
                           // parts the share of the colour of the part; z 1: cut by the section,
                           // w for edges that are hidden: 1 dashed, -1 only the outline of the body
    matter: vec4<f32>,     // faces: x seed of the pattern, yz heart of the trunk across the grain or, for glued
                           // timber, thickness of a lamella and number of that in the middle, w where the
                           // middle of the mesh lies along the grain
};

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var shade_tex: texture_2d<f32>;   // half the size: light that arrives, depth in mm
@group(1) @binding(0) var<uniform> item: Item;

// The same for each element, of which many are drawn at once.
struct Copy {
    @location(4) x: vec4<f32>,
    @location(5) y: vec4<f32>,
    @location(6) z: vec4<f32>,
    @location(7) origin: vec4<f32>,
    @location(8) color: vec4<f32>,
    @location(9) state: vec4<f32>,
    @location(10) extra: vec4<f32>,
    @location(11) matter: vec4<f32>,
};

fn item_of(own: Copy) -> Item {
    return Item(mat4x4(own.x, own.y, own.z, own.origin), own.color, own.state, own.extra, own.matter);
}

fn taken_away(p: vec3<f32>) -> bool {
    let at = vec4(p, 1.0);
    let ends = max(dot(g.planes[0], at), dot(g.planes[1], at));
    let beside = max(dot(g.planes[2], at), dot(g.planes[3], at));
    let over = max(dot(g.planes[4], at), dot(g.planes[5], at));
    return max(ends, max(beside, over)) > g.pixel.w;
}

// The size of a pixel in the world at a depth.
fn pixel_at(depth: f32) -> f32 {
    return g.pixel.x * depth + g.pixel.y;
}

// ---- what lies in the same plane ----
//
// Two faces in one plane fill the same pixels at the same depth, and rounding would decide anew for
// each of them. So everything that can share a plane has a number of steps, and the larger number is
// seen. A step moves a face outwards along its normal by about a fortieth of a pixel, less than
// anything that could be seen and more than the rounding. On the screen the step is linear, so it is
// the same for faces with other corners in the same plane.
//
// A face seen nearly from its edge is steep, and there the same step means much depth: several pixels, more
// than a sheet is thick, so that the side of a stud came through the sheet before it as a thin line. What
// lies in a plane that steep therefore steps back instead of forward: all of it by the same amount, so
// that the order among them stays. A face turned away from the eye, the inside of a body, steps back at least as
// far, or it would come out at the rim of a steep side.

const PART_STEPS: f32 = 12.0; // small parts before the elements they sit in
const MOST_STEPS: f32 = 12.0; // that take part in stepping back; what has more stands out on purpose
const CUT_STEPS: f32 = 13.0;  // what the section fills before faces that are flush with it

// Moves a place on the screen nearer by these steps. `normal` is that of the face through the point
// `p`; without one the face counts as seen from the front.
fn stepped(clip: vec4<f32>, normal: vec3<f32>, p: vec3<f32>, steps: f32) -> vec4<f32> {
    // What is seen flatter than one in fifty counts as that flat.
    const FLATTEST: f32 = 0.02;
    let flat = length(vec2(dot(normal, g.right.xyz), dot(normal, g.up.xyz)));
    if (g.light.w > 0.5) {
        // By how many pixels the depth grows from one pixel to the next, for each millimetre of depth.
        // The same for all corners of a face, also for those behind the eye, so that it stays flat.
        let slope = flat / max(abs(dot(normal, p)), max(FLATTEST * flat * g.fill.w, 1e-6));
        // From 45 degrees on, at the distance of what one looks at.
        let even = 1.0 / max(g.fill.w, 1e-6);
        let back = MOST_STEPS * max(slope - even, select(0.0, even / FLATTEST, dot(normal, p) > 0.0));
        let by = g.pixel.x * (steps * 0.03 + (steps * slope - back) * clip.w / 48.0);
        return vec4(clip.xy, clip.z * (1.0 + by), clip.w);
    }
    let slope = flat / max(abs(dot(normal, g.forward.xyz)), max(FLATTEST * flat, 1e-6));
    let inside = dot(normal, g.forward.xyz) > 0.0;
    let back = MOST_STEPS * max(slope - 1.0, select(0.0, 1.0 / FLATTEST, inside));
    let by = steps * 5e-7 + g.pixel.y * g.right.w * (steps * 0.03 + (steps * slope - back) / 48.0);
    return vec4(clip.xy, clip.z + by, clip.w);
}

// The colour of something that is highlighted, under the cursor or selected.
fn tinted(color: vec3<f32>, state: vec4<f32>, pixel: vec2<f32>) -> vec3<f32> {
    var base = color;
    if (state.z > 2.5) {
        // Diagonal bands distinguish the draft even without colour.
        let stripe = fract((pixel.x + pixel.y) / 12.0) < 0.25;
        base = mix(base, g.selection.rgb, select(0.35, 0.9, stripe));
    } else if (state.z > 1.5) {
        base = mix(base, g.partner.rgb, 0.55);
    } else if (state.z > 0.5) {
        base = mix(base, g.finding.rgb, 0.55);
    }
    if (state.y > 0.5) {
        base = mix(base, g.hover.rgb, 0.40);
    }
    if (state.x > 0.5) {
        base = mix(base, g.selection.rgb, 0.50);
    }
    return base;
}

// ---- corners ----
//
// The corners of what is drawn without a mesh follow from their number by arithmetic. They are not
// looked up in an array: on one old card nothing arrived of a draw that did. For the same reason no shader
// of ours has an index that is worked out, neither into an array nor into a vector.

// One triangle that covers the whole picture: (-1, -1), (3, -1), (-1, 3).
fn whole_corner(i: u32) -> vec2<f32> {
    return vec2(f32(i32(i & 1u) * 4 - 1), f32(i32(i >> 1u) * 4 - 1));
}

// Two triangles that fill a square from 0 to 1: (0, 0), (1, 0), (1, 1) and (0, 0), (1, 1), (0, 1).
fn square_corner(index: u32) -> vec2<f32> {
    let i = index % 6u;
    let x = i == 1u || i == 2u || i == 4u;
    let y = i == 2u || i >= 4u;
    return select(vec2(0.0), vec2(1.0), vec2(x, y));
}

// A strip of an edge has four of them: (0, 0), (1, 0), (1, 1), (0, 1).
fn strip_corner(index: u32) -> vec2<f32> {
    let i = index % 4u;
    return select(vec2(0.0), vec2(1.0), vec2(i == 1u || i == 2u, i >= 2u));
}

// ---- background ----

struct BgOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) t: f32,
};

@vertex
fn vs_bg(@builtin(vertex_index) i: u32) -> BgOut {
    var out: BgOut;
    let xy = whole_corner(i);
    out.pos = vec4(xy, 0.0, 1.0);
    out.t = 0.5 - 0.5 * xy.y;   // 0 at the top, 1 at the bottom
    return out;
}

@fragment
fn fs_bg(in: BgOut) -> @location(0) vec4<f32> {
    return vec4(mix(g.bg_top.rgb, g.bg_bottom.rgb, clamp(in.t, 0.0, 1.0)), 1.0);
}

// The background at a place of the picture, in pixels.
fn ground_at(at: vec2<f32>) -> vec3<f32> {
    return mix(g.bg_top.rgb, g.bg_bottom.rgb, clamp(at.y / g.viewport.y, 0.0, 1.0));
}

// ---- faces ----

struct FaceIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
};

// One copy of a small part.
struct PartIn {
    @location(4) x: vec4<f32>,       // w selected
    @location(5) y: vec4<f32>,       // w hovered
    @location(6) z: vec4<f32>,       // w highlight
    @location(7) origin: vec4<f32>,  // w line width
    @location(8) color: vec4<f32>,   // w what fills the faces, as `extra.y`
};

struct FaceOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) @interpolate(flat) color: vec4<f32>,
    @location(3) @interpolate(flat) state: vec4<f32>, // x selected, y hovered, z highlight, w what fills it
    @location(4) local: vec3<f32>,   // the place in the body
    @location(5) side: vec3<f32>,    // the normal there
    @location(6) @interpolate(flat) matter: vec4<f32>,
};

@vertex
fn vs_face(in: FaceIn, own: Copy) -> FaceOut {
    let item = item_of(own);
    var out: FaceOut;
    let w = item.model * vec4(in.pos, 1.0);
    out.world = w.xyz;
    out.normal = (item.model * vec4(in.normal, 0.0)).xyz;
    out.clip = stepped(g.view_proj * w, out.normal, out.world, item.state.w);
    out.color = item.color;
    out.state = vec4(item.state.xy, item.extra.xy);
    out.local = in.pos + vec3(item.matter.w, 0.0, 0.0);
    out.side = in.normal;
    out.matter = vec4(item.state.z, item.matter.xyz);
    return out;
}

@vertex
fn vs_part(in: FaceIn, part: PartIn) -> FaceOut {
    var out: FaceOut;
    let turn = mat3x3(part.x.xyz, part.y.xyz, part.z.xyz);
    out.world = turn * in.pos + part.origin.xyz;
    out.normal = turn * in.normal;
    out.clip = stepped(g.view_proj * vec4(out.world, 1.0), out.normal, out.world, PART_STEPS);
    out.color = vec4(part.color.rgb, 1.0);
    out.state = vec4(part.x.w, part.y.w, part.z.w, part.color.w);
    out.local = in.pos;
    out.side = in.normal;
    out.matter = vec4(0.0);
    return out;
}

// How much light from the sky arrives at a place of the picture. The four pixels around it in the small
// picture count as far as they show something at the same depth.
fn sky_at(at: vec2<f32>, depth: f32) -> f32 {
    if (g.eye.w < 0.5) {
        return 1.0;
    }
    let place = at * 0.5 - 0.5;
    let first = floor(place);
    let part = place - first;
    let limit = vec2<i32>(textureDimensions(shade_tex)) - 1;
    let pixel = pixel_at(depth);
    var sum = 0.0;
    var all = 0.0;
    for (var i = 0; i < 4; i++) {
        let step = vec2(i & 1, i >> 1u);
        let found = textureLoad(shade_tex, clamp(vec2<i32>(first) + step, vec2(0), limit), 0).xy;
        let near = select(1.0 - part, part, step == vec2(1));
        let off = (found.y - depth) / (6.0 * pixel);
        let share = (near.x * near.y + 0.01) / (0.01 + off * off * off * off);
        sum += share * found.x;
        all += share;
    }
    return sum / all;
}

const WARM = vec3<f32>(1.02, 1.0, 0.95);

// Which patterns a pipeline knows: none, the wood of solid timbers and layers of it, or all others. Each has only
// its own, since Direct3D 12 takes long to make a long program, and the application waits for it when it starts.
override PATTERNS: u32 = 0u;
const OF_WOOD: u32 = 1u;
const OF_OTHERS: u32 = 2u;

fn lit(in: FaceOut) -> vec4<f32> {
    let strength = g.viewport.z;
    var color = in.color.rgb;
    let dx = dpdx(in.local);
    let dy = dpdy(in.local);
    if (in.state.w > 0.5) {
        return vec4(tinted(ground_at(in.clip.xy), in.state, in.clip.xy), in.color.a);
    }
    if (PATTERNS != 0u && strength > 0.0 && in.matter.x > 0.5) {
        let spot = Spot(in.local, dx, dy, normalize(in.side), in.matter.y);
        color = made_of(color, spot, in.matter, strength);
    }
    let base = tinted(color, in.state, in.clip.xy);
    var n = normalize(in.normal);
    var v = -g.forward.xyz;
    if (g.light.w > 0.5) {
        v = normalize(-in.world);
    }
    if (dot(n, v) < 0.0) {
        n = -n;
    }
    // The sky lights from above and the ground a little from below; a lamp from above on the left and
    // a weak one on the right keep the walls apart.
    let around = mix(g.ground.rgb, g.sky.rgb, n.z * 0.5 + 0.5);
    let lamps = g.ground.w * max(dot(n, g.light.xyz), 0.0) * WARM + g.sky.w * max(dot(n, g.fill.xyz), 0.0);
    // The shade takes the light from around, and some of that of the lamps, which are large.
    let sky = sky_at(in.clip.xy, dot(in.world, g.forward.xyz));
    let light = around * sky + lamps * mix(1.0, sky, 0.5);
    return vec4(base * light, in.color.a);
}

@fragment
fn fs_face(in: FaceOut) -> @location(0) vec4<f32> {
    return lit(in);
}

// With a section. The inside of a body can only be seen through the cut, so it gets the colour of a
// cut face. It shows where a mesh has a gap and the filling of the cut a strip less.
@fragment
fn fs_face_cut(in: FaceOut, @builtin(front_facing) outside: bool) -> @location(0) vec4<f32> {
    if (taken_away(in.world)) {
        discard;
    }
    if (!outside && in.state.w < 1.5) {
        return vec4(tinted(cut_fill(in.color.rgb), in.state, in.clip.xy), in.color.a);
    }
    return lit(in);
}

// ---- lines: one instance per piece, drawn as a flat strip that faces the eye ----

struct LineOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) along: f32,
    @location(2) depth: f32,
    @location(3) across: f32,     // pixels from the middle of the line, times `depth`
    @location(4) width: f32,      // in pixels
    @location(5) @interpolate(flat) style: f32,
};

const DASHED: f32 = 1.0;
const DASH_DOTTED: f32 = 2.0;
const CROSS_UP: f32 = 3.0;     // two strokes of a point
const CROSS_DOWN: f32 = 4.0;

fn no_line() -> LineOut {
    var out: LineOut;
    out.clip = vec4(2.0, 2.0, 2.0, 1.0);
    return out;
}

// Keeps the stretch of a line where a function is not positive; it is given at both ends.
fn keep(stretch: vec2<f32>, a: f32, b: f32) -> vec2<f32> {
    if (a <= 0.0 && b <= 0.0) {
        return stretch;
    }
    if (a > 0.0 && b > 0.0) {
        return vec2(1.0, 0.0);
    }
    let t = a / (a - b);
    if (a > 0.0) {
        return vec2(max(stretch.x, t), stretch.y);
    }
    return vec2(stretch.x, min(stretch.y, t));
}

// The same for what a plane of the section takes away.
fn keep_off(stretch: vec2<f32>, a: vec3<f32>, b: vec3<f32>, plane: vec4<f32>) -> vec2<f32> {
    return keep(stretch, dot(plane, vec4(a, 1.0)) - g.pixel.w, dot(plane, vec4(b, 1.0)) - g.pixel.w);
}

// The stretch of a line before the eye and, if asked for, beside the section.
fn seen(a: vec3<f32>, b: vec3<f32>, cut: bool) -> vec2<f32> {
    var stretch = vec2(0.0, 1.0);
    if (g.light.w > 0.5) {
        let near = g.clip.x * 1.001;
        stretch = keep(stretch, near - dot(a, g.forward.xyz), near - dot(b, g.forward.xyz));
    }
    if (cut) {
        stretch = keep_off(stretch, a, b, g.planes[0]);
        stretch = keep_off(stretch, a, b, g.planes[1]);
        stretch = keep_off(stretch, a, b, g.planes[2]);
        stretch = keep_off(stretch, a, b, g.planes[3]);
        stretch = keep_off(stretch, a, b, g.planes[4]);
        stretch = keep_off(stretch, a, b, g.planes[5]);
    }
    return stretch;
}

fn depth_of(p: vec3<f32>) -> f32 {
    return dot(p, g.forward.xyz);
}

// The place on the screen in pixels from the middle.
fn screen(p: vec3<f32>) -> vec2<f32> {
    return vec2(dot(p, g.right.xyz), dot(p, g.up.xyz)) / pixel_at(depth_of(p));
}

// How the place on the screen moves for each millimetre along a direction.
fn screen_way(p: vec3<f32>, way: vec3<f32>) -> vec2<f32> {
    let flat = vec2(dot(way, g.right.xyz), dot(way, g.up.xyz));
    return (flat - screen(p) * g.pixel.x * dot(way, g.forward.xyz)) / pixel_at(depth_of(p));
}

// The place on the screen that an offset in pixels from a point leads to, `nearer` millimetres
// before it.
fn beside(p: vec3<f32>, off: vec2<f32>, nearer: f32) -> vec4<f32> {
    let xy = (screen(p) + off) / (g.viewport.xy * 0.5);
    if (g.light.w > 0.5) {
        let depth = max(depth_of(p) - nearer, g.clip.x);
        return vec4(xy * depth, g.clip.x, depth);
    }
    return vec4(xy, (g.view_proj * vec4(p, 1.0)).z + nearer * g.right.w, 1.0);
}

// Aids, grid and work plane.
struct LineIn {
    @location(0) a: vec4<f32>,      // xyz, width in pixels
    @location(1) b: vec4<f32>,      // xyz, alpha at b
    @location(2) color: vec4<f32>,  // rgb, alpha at a
    @location(3) run: vec4<f32>,    // length of the line up to a and up to b, style
};

@vertex
fn vs_line(@builtin(vertex_index) index: u32, in: LineIn) -> LineOut {
    let start = (item.model * vec4(in.a.xyz, 1.0)).xyz;
    let finish = (item.model * vec4(in.b.xyz, 1.0)).xyz;
    let stretch = seen(start, finish, item.extra.z > 0.5);
    if (stretch.x > stretch.y) {
        return no_line();
    }
    let a = mix(start, finish, stretch.x);
    let b = mix(start, finish, stretch.y);
    let style = in.run.z;
    let width = max(in.a.w * item.state.z, 0.5);
    let half_width = max(width, 1.0) * 0.5;
    var reach = half_width;
    var way = screen(b) - screen(a);
    if (style > 2.5) {
        way = vec2(0.70711, select(0.70711, -0.70711, style > 3.5));
        reach = 5.0 * g.pixel.z;
    } else if (length(way) < 1e-4) {
        way = vec2(1.0, 0.0);
    } else {
        way = normalize(way);
    }
    let corner = square_corner(index);
    let end = corner.x;
    let side = (corner.y * 2.0 - 1.0) * (half_width + 0.5);
    let p = select(a, b, end > 0.5);
    let off = vec2(-way.y, way.x) * side + way * ((end * 2.0 - 1.0) * reach);
    // On a face that is seen flat, one side of the line would lie in it.
    let depth = depth_of(p);
    let nearer = g.clip.y * depth + g.clip.z + pixel_at(depth) * half_width;
    var tint = in.color;
    if (item.extra.y > 0.5) {
        tint = vec4(1.0, 1.0, 1.0, tint.a);
    }
    let at = mix(stretch.x, stretch.y, end);
    var out: LineOut;
    out.clip = beside(p, off, nearer);
    out.color = vec4(tint.rgb * item.color.rgb, mix(tint.a, in.b.w, at) * item.color.a);
    out.along = mix(in.run.x, in.run.y, at);
    out.depth = out.clip.w;
    out.across = side * out.clip.w;
    out.width = width;
    out.style = style;
    return out;
}

// ---- edges of bodies ----
//
// An edge knows the faces on both sides. So it is known without a look at the depth buffer whether
// the body hides it, whether it is an outline of the body, and how much room there is on the screen
// between it and the next edge. Each half of its strip lies in the plane of the face that is seen
// there. That is why half a step is enough to keep it before the faces, and no edge shines through a
// sheet, however thin and far away the sheet is.

struct EdgeIn {
    @location(0) a: vec4<f32>,      // xyz, length of the line up to a; -1 a straight edge, -2 a line
                                    // inside a round face, which is drawn only as its outline
    @location(1) b: vec4<f32>,      // xyz, length up to b
    @location(2) one: vec4<f32>,    // normal of the face to the left of the way from a to b, seen from
                                    // outside, and how far the face reaches from the edge; 0 not known
    @location(3) other: vec4<f32>,  // the same to the right
};

struct Ink {
    color: vec4<f32>,
    width: f32,
    cut: bool,
};

struct Side {
    seen: bool,
    // Where the face lies on the screen from the edge: pixels across the line, with sign.
    room: f32,
};

fn side_of(p: vec3<f32>, normal: vec3<f32>, inwards: vec3<f32>, reach: f32, across: vec2<f32>) -> Side {
    var side: Side;
    var to_eye = -g.forward.xyz;
    if (g.light.w > 0.5) {
        to_eye = -p;
    }
    side.seen = dot(normal, to_eye) > 0.0;
    side.room = dot(screen_way(p, inwards), across) * reach;
    return side;
}

// How much nearer than a point of a face the face is, `off` millimetres beside it in the picture.
fn slope(p: vec3<f32>, normal: vec3<f32>, off: vec3<f32>) -> f32 {
    let rises = dot(normal, off);
    if (g.light.w < 0.5) {
        return rises / min(dot(normal, g.forward.xyz), -1e-6);
    }
    return depth_of(p) * rises / min(dot(normal, p + off), -1e-6);
}

// Edges with little room beside them are lighter and thinner, so that a small part far away keeps its
// colour instead of becoming a dark lump.
fn weight(room: f32) -> f32 {
    return 1.0 - exp(-room / (9.0 * g.pixel.z));
}

fn edge(index: u32, in: EdgeIn, model: mat4x4<f32>, ink: Ink, item: Item) -> LineOut {
    let through = item.state.x > 0.5;
    let least = item.state.y;
    let hidden_only = abs(item.extra.w) > 0.5;
    let start = (model * vec4(in.a.xyz, 1.0)).xyz;
    let finish = (model * vec4(in.b.xyz, 1.0)).xyz;
    let one = (model * vec4(in.one.xyz, 0.0)).xyz;
    let other = (model * vec4(in.other.xyz, 0.0)).xyz;
    let known = dot(one, one) > 0.5 && dot(other, other) > 0.5;
    let stretch = seen(start, finish, ink.cut);
    if (stretch.x > stretch.y) {
        return no_line();
    }
    let a = mix(start, finish, stretch.x);
    let b = mix(start, finish, stretch.y);
    let course = (finish - start) / max(length(finish - start), 1e-9);
    var way = screen(b) - screen(a);
    // An edge that runs away from the eye is a point on the screen, and what lies beside it says nothing.
    let long = smoothstep(1.0, 4.0, length(way));
    if (length(way) < 1e-4) {
        way = vec2(1.0, 0.0);
    } else {
        way = normalize(way);
    }
    let across = vec2(-way.y, way.x);

    let corner = strip_corner(index);
    let end = corner.x;
    let p = select(a, b, end > 0.5);
    let left = side_of(p, one, cross(one, course), in.one.w, across);
    let right = side_of(p, other, cross(course, other), in.other.w, across);
    let outline = left.seen != right.seen;
    let round = in.a.w < -1.5;
    if (known && round && !outline) {
        return no_line();
    }
    if (known && !left.seen && !right.seen && !through) {
        return no_line();
    }
    if (known && !outline && item.extra.w < -0.5) {
        return no_line();
    }

    let depth = depth_of(p);
    let pixel = pixel_at(depth);
    // Strength: an outline, an edge between two faces that are seen, an edge at the back.
    var strength = 1.0;
    var width = 1.3;
    if (known) {
        var rooms = abs(vec2(left.room, right.room));
        if (round) {
            // At its outline a round face is seen flat, but it bends towards the eye.
            rooms = vec2(in.one.w, in.other.w) / pixel;
        }
        if (in.a.w < 0.0) {
            // A short edge at the end of a slim part is as light as the long ones beside it.
            rooms = min(rooms, vec2(length(screen_way(p, finish - start))));
        }
        if (outline) {
            strength = weight(select(rooms.y, rooms.x, left.seen));
            width = mix(0.8, 1.3, strength);
        } else if (left.seen) {
            // Where one of the faces becomes too narrow to be seen, the edge takes over as outline.
            let inner = smoothstep(1.0, 5.0, min(rooms.x, rooms.y) / g.pixel.z);
            strength = weight(max(rooms.x, rooms.y));
            width = mix(0.8, mix(1.3, 1.0, inner), strength);
            strength *= mix(1.0, 0.72, inner);
        } else {
            strength = 0.55 * weight(max(rooms.x, rooms.y));
            width = 0.9;
        }
        strength = mix(least, 1.0, strength);
    }
    width = max(width * ink.width, 0.5);
    let half_width = max(width, 1.0) * 0.5;

    // The strip has a half on each side of the edge.
    let half_sign = select(-1.0, 1.0, index % 8u >= 4u);
    var side = half_sign * corner.y * (half_width + 0.5);
    var normal = vec3(0.0);
    var most = 1e9;
    if (known && (left.seen || right.seen)) {
        var by_left = left.seen;
        if (left.seen && right.seen) {
            by_left = left.room * half_sign > right.room * half_sign;
        }
        normal = select(other, one, by_left);
        let room = select(right.room, left.room, by_left);
        let inside = room * half_sign > 0.0;
        if (hidden_only && outline) {
            // Beside an outline that is seen in full, the body behind it must not show a hidden half.
            if (!inside) {
                return no_line();
            }
            side *= 2.0;
        }
        if (inside && !round) {
            // Not beyond the far end of the face: there the strip would stand before other bodies.
            side *= min(abs(room) / max(abs(side), 1e-3), 1.0);
            // And not nearer than the face itself. Beside an edge that runs away from the eye, the plane of a
            // face seen nearly from its edge soon comes metres nearer, where the face has long ended.
            let inwards = select(cross(course, other), cross(one, course), by_left);
            let deep = select(in.other.w, in.one.w, by_left) * max(-dot(inwards, g.forward.xyz), 0.0);
            let from_a = depth_of(a);
            let from_b = depth_of(b);
            let open = min(long, smoothstep(0.5, 2.0, abs(room)));
            most = depth - min(from_a, from_b) + deep + open * abs(from_a - from_b) + 0.1 * pixel;
        } else if (!inside) {
            // Beyond the edge lies the same plane, but not so steep that it comes through a sheet.
            let along = abs(dot(course, g.forward.xyz)) / max(length(screen_way(p, course)), 1e-6);
            most = long * half_width * (3.0 * pixel + along);
        }
    }
    // Longer by half its width, a line closes the corner. Not where a pixel is as thick as a sheet: the
    // end would stand before it. Pieces of a bend would overlap.
    let reach = select(0.0, half_width * clamp(1.0 - pixel / 8.0, 0.0, 1.0), in.a.w < 0.0);
    let off = across * side + way * ((end * 2.0 - 1.0) * reach);
    var nearer = 0.0;
    if (known && round) {
        // As far as a cylinder comes forward on the width of the strip.
        nearer = 1.02 * sqrt(2.0 * max(in.one.w, in.other.w) * half_width * pixel);
        most = nearer;
        normal = vec3(0.0);
    } else if (dot(normal, normal) > 0.5) {
        nearer = slope(p, normal, (g.right.xyz * off.x + g.up.xyz * off.y) * pixel);
    } else if (!known) {
        nearer = g.clip.y * depth + g.clip.z + pixel * half_width;
    }
    nearer = clamp(nearer, -1e3 * pixel, most);

    var out: LineOut;
    out.clip = stepped(beside(p, off, nearer), normal, p, item.state.w);
    out.color = vec4(ink.color.rgb, ink.color.a * strength);
    let at = mix(stretch.x, stretch.y, end);
    out.along = mix(in.a.w, in.b.w, at);
    if (in.a.w < 0.0) {
        // Parallel lines count their dashes from the same place. Two that lie one behind the other,
        // as in every view along an axis, would fill each other's gaps otherwise.
        let uphill = select(-1.0, 1.0, dot(course, vec3(1.0, 0.1234, 0.01567)) > 0.0);
        out.along = dot(p + g.eye.xyz, course) * uphill;
    }
    out.depth = out.clip.w;
    out.across = side * out.clip.w;
    if (hidden_only && outline) {
        out.across -= half_sign * half_width * out.clip.w;
    }
    out.width = width;
    out.style = max(item.extra.w, 0.0);
    return out;
}

@vertex
fn vs_edge(@builtin(vertex_index) index: u32, in: EdgeIn, own: Copy) -> LineOut {
    let item = item_of(own);
    var ink: Ink;
    ink.color = item.color;
    ink.width = item.state.z;
    ink.cut = item.extra.z > 0.5;
    return edge(index, in, item.model, ink, item);
}

// The edges of small parts: one instance per part, eight corners per piece. The item gives what is
// the same for all of them.
@vertex
fn vs_part_edge(@builtin(vertex_index) index: u32, in: EdgeIn, part: PartIn) -> LineOut {
    let model = mat4x4(vec4(part.x.xyz, 0.0), vec4(part.y.xyz, 0.0), vec4(part.z.xyz, 0.0), vec4(part.origin.xyz, 1.0));
    var ink: Ink;
    ink.width = part.origin.w;
    ink.cut = true;
    ink.color = vec4(mix(item.color.rgb, part.color.rgb, item.extra.y), item.color.a);
    if (part.x.w > 0.5) {
        ink.color = vec4(g.selection.rgb, item.color.a);
    } else if (part.y.w > 0.5) {
        ink.color = vec4(g.hover.rgb, item.color.a);
    } else if (part.z.w > 1.5) {
        ink.color = vec4(g.partner.rgb, item.color.a);
    } else if (part.z.w > 0.5) {
        ink.color = vec4(g.finding.rgb, item.color.a);
    }
    return edge(index, in, model, ink, item);
}

// How much of a pixel lies between two places along a line.
fn stroke(at: f32, from_: f32, to_: f32, pixel: f32) -> f32 {
    return clamp((at - from_) / pixel + 0.5, 0.0, 1.0) * clamp((to_ - at) / pixel + 0.5, 0.0, 1.0);
}

// Dashes have a length in the world, at powers of two, so they lie still while the view turns.
fn dashes(in: LineOut) -> f32 {
    if (in.style < 0.5 || in.style > 2.5) {
        return 1.0;
    }
    let pixel = pixel_at(in.depth);
    let dotted = in.style > 1.5;
    let wanted = select(14.0, 30.0, dotted) * g.pixel.z * pixel;
    let period = exp2(round(log2(wanted)));
    let at = fract(in.along / period + 0.1) * period;
    if (dotted) {
        return max(stroke(at, 0.1 * period, 0.72 * period, pixel), stroke(at, 0.86 * period, 0.94 * period, pixel));
    }
    return stroke(at, 0.1 * period, 0.7 * period, pixel);
}

@fragment
fn fs_line(in: LineOut) -> @location(0) vec4<f32> {
    // The share of the pixel that the line covers makes its sides smooth. A line thinner than a pixel
    // is a pixel wide and lighter.
    let inside = clamp(max(in.width, 1.0) * 0.5 + 0.5 - abs(in.across / in.depth), 0.0, 1.0);
    let share = inside * min(in.width, 1.0) * in.color.a * dashes(in);
    // Colours are mixed as light, where half a dark line on a bright face is nearly as bright as the
    // face. The eye expects the middle between the two.
    let bright = clamp(4.0 * dot(in.color.rgb, vec3(0.2126, 0.7152, 0.0722)), 0.0, 1.0);
    return vec4(in.color.rgb, mix(1.0 - pow(1.0 - share, 2.2), share, bright));
}

// ---- lettering ----

@group(2) @binding(0) var atlas: texture_2d<f32>;
@group(2) @binding(1) var atlas_sampler: sampler;

struct LetterOut {
    @builtin(position) clip: vec4<f32>,
    // Sampled inside the shape: its soft rim runs out to nothing, and beyond it come wrong colours.
    @location(0) @interpolate(perspective, centroid) uv: vec2<f32>,
    @location(1) @interpolate(perspective, centroid) color: vec4<f32>,
};

@vertex
fn vs_letter(@location(0) pos: vec3<f32>, @location(1) uv: vec2<f32>, @location(2) color: vec4<f32>) -> LetterOut {
    var out: LetterOut;
    out.clip = vec4(pos, 1.0);
    out.uv = uv;
    out.color = color;
    return out;
}

// Colours are sRGB with premultiplied alpha, as epaint makes them.
@fragment
fn fs_letter(in: LetterOut) -> @location(0) vec4<f32> {
    let color = in.color * textureSample(atlas, atlas_sampler, in.uv);
    let plain = color.rgb / max(color.a, 1e-4);
    let low = plain / 12.92;
    let high = pow((plain + 0.055) / 1.055, vec3(2.4));
    return vec4(select(high, low, plain < vec3(0.04045)) * color.a, color.a);
}
