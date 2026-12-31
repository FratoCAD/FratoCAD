// ---- foam ----
//
// Its skin comes as a mesh that is made anew while it grows. The fine wrinkles and pores are worked out here, in the
// space of the foam, in sizes that go with that of its lumps.

struct FoamIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec4<f32>,
    @location(2) look: vec4<f32>,    // how hard, how open, size of a cell of the grid as a power of two from -64 on
};

struct FoamOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) place: vec3<f32>,
    @location(2) normal: vec3<f32>,
    @location(3) look: vec2<f32>,
    @location(4) @interpolate(flat) cell: f32,
};

fn foam_out(in: FoamIn, nearer: f32) -> FoamOut {
    var out: FoamOut;
    let at = item.model * vec4(in.pos, 1.0);
    out.world = at.xyz;
    out.place = in.pos;
    out.normal = in.normal.xyz;
    out.look = in.look.xy;
    out.cell = exp2(round(in.look.z * 255.0) - 64.0);
    out.clip = g.view_proj * vec4(at.xyz + to_eye(at.xyz) * nearer * out.cell, 1.0);
    return out;
}

@vertex
fn vs_foam(in: FoamIn) -> FoamOut {
    return foam_out(in, 0.0);
}

// Where a section opens the foam one sees its far side from within, and that may lie on a board. It comes a little
// nearer, or the board would show through.
@vertex
fn vs_foam_inside(in: FoamIn) -> FoamOut {
    return foam_out(in, 0.2);
}

fn chance_at(cell: vec3<f32>) -> f32 {
    let at = vec3<u32>(vec3<i32>(cell));
    var h = (at.x * 0x8da6b343u) ^ (at.y * 0xd8163841u) ^ (at.z * 0xcb1ab31fu);
    h = (h ^ (h >> 15u)) * 0x2c1b3c6du;
    return f32((h ^ (h >> 13u)) & 0xffffu) / 65535.0;
}

// Smooth hills and dales from 0 to 1 in space: which way they rise, and the height.
fn hills(at: vec3<f32>) -> vec4<f32> {
    let cell = floor(at);
    let t = at - cell;
    let s = t * t * (3.0 - 2.0 * t);
    let ds = 6.0 * t * (1.0 - t);
    let a = chance_at(cell);
    let b = chance_at(cell + vec3(1.0, 0.0, 0.0));
    let c = chance_at(cell + vec3(0.0, 1.0, 0.0));
    let d = chance_at(cell + vec3(1.0, 1.0, 0.0));
    let e = chance_at(cell + vec3(0.0, 0.0, 1.0));
    let f = chance_at(cell + vec3(1.0, 0.0, 1.0));
    let h = chance_at(cell + vec3(0.0, 1.0, 1.0));
    let i = chance_at(cell + vec3(1.0, 1.0, 1.0));
    let low = vec2(mix(a, b, s.x), mix(c, d, s.x));
    let high = vec2(mix(e, f, s.x), mix(h, i, s.x));
    let rises = vec3(
        mix(mix(b - a, d - c, s.y), mix(f - e, i - h, s.y), s.z),
        mix(low.y - low.x, high.y - high.x, s.z),
        mix(high.x, high.y, s.y) - mix(low.x, low.y, s.y),
    );
    return vec4(rises * ds, mix(mix(low.x, low.y, s.y), mix(high.x, high.y, s.y), s.z));
}

// Small round holes, about one in every second cell: 1 in the middle of one.
fn pores(at: vec3<f32>) -> f32 {
    let cell = floor(at);
    let one = chance_at(cell);
    let off = 0.3 * (vec3(one, fract(one * 41.77), fract(one * 97.13)) - 0.5);
    let size = 0.16 + 0.22 * fract(one * 211.7);
    return (1.0 - smoothstep(0.5 * size, size, length(at - cell - 0.5 - off))) * step(0.45, fract(one * 17.31));
}

const FRESH = vec3<f32>(0.95, 0.85, 0.56);
const HARD = vec3<f32>(0.86, 0.65, 0.29);

fn to_eye(world: vec3<f32>) -> vec3<f32> {
    if (g.light.w > 0.5) {
        return normalize(-world);
    }
    return -g.forward.xyz;
}

// How far one has to go back from a place towards the eye to the plane that took away what was before it.
fn back_to(plane: vec4<f32>, world: vec3<f32>, way: vec3<f32>) -> f32 {
    let rise = dot(plane.xyz, way);
    if (rise <= 1e-6) {
        return 1e30;
    }
    return max(-(dot(plane.xyz, world) + plane.w) / rise, 0.0);
}

// The inside where the section or the eye went through: even, with the bubbles it is full of.
fn foam_inside(in: FoamOut, pixel: f32) -> vec3<f32> {
    let way = to_eye(in.world);
    let ends = min(back_to(g.planes[0], in.world, way), back_to(g.planes[1], in.world, way));
    let beside = min(back_to(g.planes[2], in.world, way), back_to(g.planes[3], in.world, way));
    let over = min(back_to(g.planes[4], in.world, way), back_to(g.planes[5], in.world, way));
    let back = min(ends, min(beside, over));
    var place = in.place;
    if (back < 1e29) {
        place += way * back;
    }
    let size = 0.45 * in.cell;
    let holes = max(pores(place / size), pores(place / (1.9 * size) + 7.3));
    let seen = visible(size, pixel);
    let body = mix(FRESH, HARD, 0.25 + 0.5 * in.look.x) * 0.93;
    return cut_fill(body * mix(0.90, 1.0 - 0.42 * holes, seen));
}

// Among lines alone: the outline and the folds between the lumps, like a cloud in a drawing. `step` is how much
// `facing` changes from pixel to pixel.
fn foam_ink(in: FoamOut, facing: f32, step: f32) -> f32 {
    let edge = 1.0 - smoothstep(0.6, 1.6, abs(facing) / max(step, 1e-6) / g.pixel.z);
    let fold = 0.8 * (1.0 - smoothstep(0.50, 0.62, in.look.y));
    return max(edge, fold);
}

// Cut by a section, or among lines.
@fragment
fn fs_foam_cut(in: FoamOut, @builtin(front_facing) outside: bool) -> @location(0) vec4<f32> {
    let facing = dot(normalize(in.normal), to_eye(in.world));
    let step = fwidth(facing);
    if (taken_away(in.world)) {
        discard;
    }
    if (item.extra.x > 0.5) {
        let ink = foam_ink(in, facing, step);
        if (item.extra.x > 1.5 && ink < 0.4) {
            discard;
        }
        return vec4(mix(ground_at(in.clip.xy), item.color.rgb, ink), 1.0);
    }
    if (!outside) {
        return vec4(foam_inside(in, pixel_at(dot(in.world, g.forward.xyz))), 1.0);
    }
    return foam_lit(in);
}

// Whole. Nothing is left out here, so the graphics card can skip what is hidden.
@fragment
fn fs_foam(in: FoamOut) -> @location(0) vec4<f32> {
    return foam_lit(in);
}

fn foam_lit(in: FoamOut) -> vec4<f32> {
    let depth = dot(in.world, g.forward.xyz);
    let pixel = pixel_at(depth);
    let v = to_eye(in.world);
    var n = normalize(in.normal);
    let hard = in.look.x;
    // Wrinkles as wide as a lump and small ones, which show as the skin dries.
    let wide = 1.6 * in.cell;
    let fine = 0.44 * in.cell;
    let large = hills(in.place / wide);
    var bend = large.xyz * 0.34;
    let near = visible(fine, pixel);
    if (near > 0.0) {
        bend += hills(in.place / fine + 3.7).xyz * mix(0.10, 0.20, hard) * near;
    }
    n = normalize(n - (bend - n * dot(bend, n)));
    let hole = 0.19 * in.cell;
    var holes = visible(hole, pixel);
    if (holes > 0.0) {
        holes *= pores(in.place / hole);
    }

    var color = mix(FRESH, HARD, hard) * mix(0.93, 1.07, large.w);
    // Light goes a little way through it, so the folds are warm and not black.
    let deep = smoothstep(0.35, 0.95, in.look.y);
    color *= mix(vec3(0.70, 0.52, 0.30), vec3(1.0), deep);
    color *= 1.0 - holes * mix(0.10, 0.34, hard);

    let sky = sky_at(in.clip.xy, depth);
    let around = mix(g.ground.rgb, g.sky.rgb, n.z * 0.5 + 0.5);
    // Soft, because of the light that wanders inside.
    let one = max((dot(n, g.light.xyz) + 0.25) / 1.25, 0.0);
    let other = max((dot(n, g.fill.xyz) + 0.25) / 1.25, 0.0);
    let lamps = g.ground.w * one * WARM + g.sky.w * other;
    let light = around * sky + lamps * mix(1.0, sky, 0.6);
    let half_way = normalize(g.light.xyz + v);
    let shine = pow(max(dot(n, half_way), 0.0), mix(38.0, 9.0, hard)) * mix(0.30, 0.03, hard) * sky;
    let rim = pow(1.0 - clamp(dot(n, v), 0.0, 1.0), 3.0) * mix(0.10, 0.03, hard);
    return vec4(color * light + (shine + rim) * g.ground.w, 1.0);
}

// The depth and the normal for the shade between things.
@fragment
fn fs_foam_near(in: FoamOut) -> @location(0) vec2<u32> {
    if (taken_away(in.world)) {
        discard;
    }
    return near_of(in.world, normalize(in.normal));
}
