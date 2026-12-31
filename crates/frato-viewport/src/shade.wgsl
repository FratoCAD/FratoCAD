
// ---- shade: what the light from the sky does not reach ----
//
// It takes a small picture of half the size with the depth and the normal of what is seen (`fs_near`).
// From that follows for each of its pixels how much stands around it (`fs_contact`), then a mean over
// the neighbours on the same face (`fs_smooth`), which the faces read when they are lit. The shadow
// on the ground comes from the same kind of picture, taken from below. Its method is the well known one
// of a few looks around in the depth picture, here with our own numbers.

@group(1) @binding(0) var near_tex: texture_2d<u32>;   // bits of the depth in mm, 0 nothing; normal
@group(1) @binding(1) var rough_tex: texture_2d<f32>;

// A normal as two numbers, on the octahedron unfolded into a square.
fn packed(n: vec3<f32>) -> u32 {
    let flat = n.xy / max(abs(n.x) + abs(n.y) + abs(n.z), 1e-9);
    let sides = select(vec2(-1.0), vec2(1.0), flat >= vec2(0.0));
    return pack2x16snorm(select(flat, (1.0 - abs(flat.yx)) * sides, n.z < 0.0));
}

fn unpacked(bits: u32) -> vec3<f32> {
    let flat = unpack2x16snorm(bits);
    let z = 1.0 - abs(flat.x) - abs(flat.y);
    let sides = select(vec2(-1.0), vec2(1.0), flat >= vec2(0.0));
    return normalize(vec3(select(flat, (1.0 - abs(flat.yx)) * sides, z < 0.0), z));
}

// Depth and normal, the latter to the right, up and forward in the picture.
fn near_of(world: vec3<f32>, normal: vec3<f32>) -> vec2<u32> {
    var n = vec3(dot(normal, g.right.xyz), dot(normal, g.up.xyz), dot(normal, g.forward.xyz));
    let to = vec3(dot(world, g.right.xyz), dot(world, g.up.xyz), dot(world, g.forward.xyz));
    let away = select(n.z, dot(n, to), g.light.w > 0.5);
    if (away > 0.0) {
        n = -n;
    }
    return vec2(bitcast<u32>(to.z), packed(n));
}

@fragment
fn fs_near(in: FaceOut) -> @location(0) vec2<u32> {
    if (taken_away(in.world)) {
        discard;
    }
    return near_of(in.world, in.normal);
}

@fragment
fn fs_near_cut(in: CutOut) -> @location(0) vec2<u32> {
    return near_of(in.world, in.normal);
}

@vertex
fn vs_whole(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return vec4(whole_corner(i), 0.0, 1.0);
}

// The place that a pixel of the small picture shows, in mm to the right, up and forward.
fn shown_at(pixel: vec2<i32>, depth: f32) -> vec3<f32> {
    let from_middle = (vec2<f32>(pixel) + 0.5) * 2.0 - g.viewport.xy * 0.5;
    return vec3(vec2(from_middle.x, -from_middle.y) * pixel_at(depth), depth);
}

const LOOKS: i32 = 12;
const REACH: f32 = 380.0;    // mm around a place that count

@fragment
fn fs_contact(@builtin(position) at: vec4<f32>) -> @location(0) f32 {
    let here = vec2<i32>(at.xy);
    let own = textureLoad(near_tex, here, 0).xy;
    if (own.x == 0u) {
        return 1.0;
    }
    let depth = bitcast<f32>(own.x);
    let pixel = 2.0 * pixel_at(depth);
    // Near by, less than the full reach, or the looks would be far apart.
    let reach = min(REACH, 0.05 * g.viewport.y * pixel);
    let far = reach / pixel;
    if (far < 1.0) {
        return 1.0;
    }
    let p = shown_at(here, depth);
    let n = unpacked(own.y);
    let limit = vec2<i32>(textureDimensions(near_tex)) - 1;
    // Sixteen different turns in each square of 4 x 4 pixels, which the mean over such a square evens
    // out. The four in a row or column are a quarter apart, for the slim faces that are not wider.
    let cell = here & vec2(3);
    let turn = f32(((cell.x + cell.y) & 3) * 4 + cell.x) / 16.0;
    var sum = 0.0;
    for (var i = 0; i < LOOKS; i++) {
        let share = (f32(i) + turn * 0.9 + 0.1) / f32(LOOKS);
        let angle = (f32(i) * 0.618034 + turn) * 6.283185;
        let look = here + vec2<i32>(round(vec2(cos(angle), sin(angle)) * max(share * far, 1.0)));
        let found = textureLoad(near_tex, clamp(look, vec2(0), limit), 0).x;
        if (found == 0u) {
            continue;
        }
        let way = (shown_at(look, bitcast<f32>(found)) - p) / reach;
        let square = dot(way, way);
        let inside = max(1.0 - square, 0.0);
        let above = max(dot(way, n) - 0.01 - 0.2 * pixel / reach, 0.0);
        sum += inside * inside * above / (square + 0.02);
    }
    let open = max(1.0 - sum * 2.6 / f32(LOOKS), 0.0);
    return mix(1.0, open, smoothstep(1.0, 4.0, far));
}

@fragment
fn fs_smooth(@builtin(position) at: vec4<f32>) -> @location(0) vec2<f32> {
    let here = vec2<i32>(at.xy);
    let own = textureLoad(near_tex, here, 0).xy;
    if (own.x == 0u) {
        return vec2(1.0, 0.0);
    }
    let depth = bitcast<f32>(own.x);
    let n = unpacked(own.y);
    let p = shown_at(here, depth);
    let pixel = 2.0 * pixel_at(depth);
    let limit = vec2<i32>(textureDimensions(near_tex)) - 1;
    var sum = 0.0;
    var all = 0.0;
    for (var y = -2; y < 2; y++) {
        for (var x = -2; x < 2; x++) {
            let look = clamp(here + vec2(x, y), vec2(0), limit);
            let found = textureLoad(near_tex, look, 0).xy;
            if (found.x == 0u) {
                continue;
            }
            // How far it lies off the plane of this face, and whether it looks the same way.
            let off = abs(dot(shown_at(look, bitcast<f32>(found.x)) - p, n)) / pixel;
            let share = max(1.0 - off, 0.0) * max(dot(unpacked(found.y), n) * 4.0 - 3.0, 0.0) + 1e-3;
            sum += share * textureLoad(rough_tex, look, 0).x;
            all += share;
        }
    }
    return vec2(sum / max(all, 1e-3), depth);
}

// ---- the shadow on the ground ----

const SPREAD: vec2<f32> = vec2(110.0, 650.0);   // mm: close around what stands there, and far

// How much of the ground is covered, by how high above it: close by only what nearly touches it.
fn covered(at: vec2<i32>) -> vec2<f32> {
    let found = textureLoad(near_tex, clamp(at, vec2(0), vec2<i32>(textureDimensions(near_tex)) - 1), 0).x;
    if (found == 0u) {
        return vec2(0.0);
    }
    let height = max(bitcast<f32>(found) - g.floor.z, 0.0);
    return exp(-vec2(height / 160.0, height / 1100.0));
}

// The mean around a place along one direction, with the weights of a bell. No pixel may be left out:
// a wall is only a few of them thick, and the shadow would get stripes. `part` is 1 for the number that is
// meant and 0 for the other.
fn bell(here: vec2<i32>, along: vec2<i32>, from_below: bool, width: f32, part: vec2<f32>) -> f32 {
    let looks = min(i32(ceil(width * 2.5)), 48);
    var sum = 0.0;
    var all = 0.0;
    for (var i = -looks; i <= looks; i++) {
        let place = f32(i) / width;
        let share = exp(-0.5 * place * place);
        let at = here + along * i;
        var found: vec2<f32>;
        if (from_below) {
            found = covered(at);
        } else {
            found = textureLoad(rough_tex, clamp(at, vec2(0), vec2<i32>(textureDimensions(rough_tex)) - 1), 0).xy;
        }
        sum += share * dot(found, part);
        all += share;
    }
    return sum / all;
}

fn spread(here: vec2<i32>, along: vec2<i32>, from_below: bool) -> vec2<f32> {
    let widths = max(SPREAD / g.pixel.y, vec2(0.7));
    return vec2(
        bell(here, along, from_below, widths.x, vec2(1.0, 0.0)),
        bell(here, along, from_below, widths.y, vec2(0.0, 1.0)),
    );
}

@fragment
fn fs_spread_across(@builtin(position) at: vec4<f32>) -> @location(0) vec2<f32> {
    return spread(vec2<i32>(at.xy), vec2(1, 0), true);
}

@fragment
fn fs_spread_along(@builtin(position) at: vec4<f32>) -> @location(0) vec2<f32> {
    return spread(vec2<i32>(at.xy), vec2(0, 1), false);
}

struct FloorOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_floor(@builtin(vertex_index) i: u32) -> FloorOut {
    let corner = square_corner(i) * 2.0 - 1.0;
    var out: FloorOut;
    out.clip = g.view_proj * vec4(g.floor.xy + corner * g.floor.w, g.floor.z, 1.0);
    // The picture was taken from below, with X to the right and Y down.
    out.uv = corner * 0.5 + 0.5;
    return out;
}

@fragment
fn fs_floor(in: FloorOut) -> @location(0) vec4<f32> {
    let shade = textureSample(atlas, atlas_sampler, in.uv).xy;
    // Half covered is nearly as dark as covered: what stands there rises above the ground as well.
    let dark = 1.0 - exp(-vec2(2.5, 4.0) * shade);
    let open = (1.0 - 0.40 * dark.x) * (1.0 - 0.50 * dark.y);
    return vec4(0.0, 0.0, 0.0, 1.0 - open);
}
