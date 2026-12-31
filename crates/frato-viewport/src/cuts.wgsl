// ---- faces made by the section ----
//
// What was cut is told by a tone and a pattern (`docs/specs/viewport.md`, "Cut faces"). A pattern lies fixed in
// the body, in millimetres, so nothing swims when the view turns. Its density comes in steps of two; on the way
// out from step to step what is too much fades. Lines are as wide as a point, at every zoom.

const OTHER: i32 = 1;
const TIMBER_ACROSS: i32 = 2;
const TIMBER_ALONG: i32 = 3;
const GLUED_ACROSS: i32 = 4;
const GLUED_ALONG: i32 = 5;
const SHEET: i32 = 6;
const GYPSUM: i32 = 7;
const INSULATION: i32 = 8;
const MINERAL: i32 = 9;
const COVERING: i32 = 10;
const MEMBRANE: i32 = 11;
const METAL: i32 = 12;
const GLASS: i32 = 13;

struct CutIn {
    @location(0) pos: vec3<f32>,
    @location(1) at: vec3<f32>,      // along and across the pattern; thickness of the layer, or in which lamella
    @location(2) made: vec2<f32>,    // number of the pattern, negative: slants to the left; how narrow the face is
    @location(3) color: vec4<f32>,   // of a small part, which has no pattern; a: number of the plane
};

struct CutOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) at: vec3<f32>,
    @location(1) depth: f32,
    @location(2) world: vec3<f32>,
    @location(3) @interpolate(flat) normal: vec3<f32>,
    @location(4) @interpolate(flat) made: vec2<f32>,
    @location(5) @interpolate(flat) color: vec3<f32>,
};

// Of the plane with this number; `shader.wgsl` says at the corners why no index is worked out.
fn normal_of(number: f32) -> vec3<f32> {
    if (number < 0.5) { return g.planes[0].xyz; }
    if (number < 1.5) { return g.planes[1].xyz; }
    if (number < 2.5) { return g.planes[2].xyz; }
    if (number < 3.5) { return g.planes[3].xyz; }
    if (number < 4.5) { return g.planes[4].xyz; }
    return g.planes[5].xyz;
}

@vertex
fn vs_cut(in: CutIn) -> CutOut {
    var out: CutOut;
    let p = item.model * vec4(in.pos, 1.0);
    let normal = normal_of(in.color.a * 65535.0);
    out.clip = stepped(g.view_proj * p, normal, p.xyz, item.state.w + CUT_STEPS);
    out.at = in.at;
    out.depth = out.clip.w;
    out.world = p.xyz;
    out.normal = normal;
    out.made = in.made;
    out.color = in.color.rgb;
    return out;
}

// Two colours mixed for the eye and not as light.
fn between(a: vec3<f32>, b: vec3<f32>, share: f32) -> vec3<f32> {
    const EYE: vec3<f32> = vec3(1.0 / 2.2);
    return pow(mix(pow(max(a, vec3(0.0)), EYE), pow(b, EYE), share), vec3(2.2));
}

// The fill and the lines of a cut face, from the colour of the material.
fn cut_fill(own: vec3<f32>) -> vec3<f32> {
    return between(own, g.cut.rgb, 0.45);
}

fn cut_ink(own: vec3<f32>) -> vec3<f32> {
    return between(own, g.cut_line.rgb, 0.60);
}

// A place in the pattern with what the next pixels to the right and below add to it.
struct Mark {
    at: vec2<f32>,
    dx: vec2<f32>,
    dy: vec2<f32>,
};

// The size of a pixel along a direction.
fn step_along(mark: Mark, way: vec2<f32>) -> f32 {
    return max(abs(dot(mark.dx, way)) + abs(dot(mark.dy, way)), 1e-6);
}

// How much of a pixel is covered by something this far from its middle line, `width` points wide.
fn drawn(off: f32, pixel: f32, width: f32) -> f32 {
    return clamp(0.5 + 0.5 * width * g.pixel.z - off / pixel, 0.0, 1.0);
}

// The same by lines at every multiple of `period`. Where the plane is seen so flat that they would run
// together, they fade away.
fn ruled(across: f32, period: f32, pixel: f32, width: f32) -> f32 {
    let off = abs(fract(across / period + 0.5) - 0.5) * period;
    return drawn(off, pixel, width) * clamp((period / pixel - 2.5) / 3.5, 0.0, 1.0);
}

// A length that is about this many points long: the power of two below it, and how far it is to the next one.
fn step_of(points: f32, depth: f32) -> vec2<f32> {
    let wanted = log2(points * g.pixel.z * pixel_at(depth));
    return vec2(exp2(floor(wanted)), fract(wanted));
}

// Lines square to `way`, which is a unit. Every second one fades before the distance doubles.
fn lines(mark: Mark, way: vec2<f32>, size: vec2<f32>) -> f32 {
    let across = dot(mark.at, way);
    let pixel = step_along(mark, way);
    let every = ruled(across + size.x, 2.0 * size.x, pixel, 1.0) * (1.0 - size.y);
    return max(every, ruled(across, 2.0 * size.x, pixel, 1.0));
}

// End grain: lines that bend like rings around a heart beside the section.
fn end_grain(mark: Mark, side: f32, narrow: f32, size: vec2<f32>) -> f32 {
    let heart = (1.15 * narrow + 45.0) * vec2(0.7071 * side, -0.7071);
    let off = mark.at - heart;
    let far = max(length(off), 1e-3);
    let pixel = step_along(mark, off / far);
    let every = ruled(far + size.x, 2.0 * size.x, pixel, 1.0) * (1.0 - size.y);
    return max(every, ruled(far, 2.0 * size.x, pixel, 1.0));
}

// Long grain: lines along the fibres, every second one broken here and there.
fn long_grain(mark: Mark, size: vec2<f32>) -> f32 {
    let way = vec2(0.0, 1.0);
    let pixel = step_along(mark, way);
    let double = 2.0 * size.x;
    let row = floor(mark.at.y / double);
    let length = 14.0 * size.x;
    let start = fract(mark.at.x / length + chance(vec2(row, 5.0), 11.0)) * length;
    let gap = 1.0 - stroke(start, 0.0, 2.2 * size.x, step_along(mark, vec2(1.0, 0.0)));
    // The gaps open as the line gets lighter, so that no line breaks at a step.
    let broken = mix(1.0, gap, min(4.0 * size.y, 1.0));
    let every = ruled(mark.at.y + size.x, double, pixel, 1.0) * (1.0 - size.y) * broken;
    return max(every, ruled(mark.at.y, double, pixel, 1.0));
}

// Dots, one in each cell and never quite in its middle.
fn dotted(mark: Mark, cell: f32) -> f32 {
    let place = mark.at / cell;
    let own = floor(place);
    let off = 0.5 * (vec2(chance(own, 3.0), chance(own, 4.0)) - 0.5);
    let way = (place - own - 0.5 - off) * cell;
    let far = length(way);
    let pixel = step_along(mark, way / max(far, 1e-6));
    let size = 1.3 + 0.7 * chance(own, 9.0);
    return drawn(far, pixel, size) * clamp((cell / pixel - 2.0) / 3.0, 0.0, 1.0);
}

// A wave along x between these heights, rounder at its ends than a sine.
fn wave(mark: Mark, middle: f32, high: f32, length: f32) -> f32 {
    let turn = 6.2832 / length;
    let rise = sin(turn * mark.at.x);
    let slope = high * turn * cos(turn * mark.at.x) * (1.36 - 1.08 * rise * rise);
    let off = mark.at.y - middle - high * rise * (1.36 - 0.36 * rise * rise);
    let steep = sqrt(1.0 + slope * slope);
    let pixel = step_along(mark, vec2(-slope, 1.0) / steep);
    let room = length / (2.0 * step_along(mark, vec2(1.0, 0.0)));
    return drawn(abs(off) / steep, pixel, 1.7) * clamp((room - 2.0) / 3.0, 0.0, 1.0);
}

fn rows_of_waves(mark: Mark, row: f32) -> f32 {
    return wave(mark, (floor(mark.at.y / row) + 0.5) * row, 0.40 * row, 0.62 * row);
}

// Slanting lines, a full and a broken one in turn.
fn in_turn(mark: Mark, way: vec2<f32>, period: f32) -> f32 {
    let across = dot(mark.at, way);
    let pixel = step_along(mark, way);
    let along = vec2(-way.y, way.x);
    let start = fract(dot(mark.at, along) / (1.7 * period)) * 1.7 * period;
    let dash = stroke(start, 0.0, 1.05 * period, step_along(mark, along));
    let full = ruled(across, 2.0 * period, pixel, 1.0);
    return max(full, ruled(across + period, 2.0 * period, pixel, 1.0) * dash);
}

fn in_pairs(mark: Mark, way: vec2<f32>, period: f32) -> f32 {
    let across = dot(mark.at, way);
    let pixel = step_along(mark, way);
    return max(ruled(across, period, pixel, 1.0), ruled(across + 0.24 * period, period, pixel, 1.0));
}

// Groups of three short slanting strokes, the groups of a row between those of the next.
fn strokes(mark: Mark, side: f32, cell: f32, thickness: f32) -> f32 {
    let row = floor(mark.at.y / cell + 0.5);
    let shift = 0.5 * (row - 2.0 * floor(0.5 * row));
    let place = vec2(fract(mark.at.x / cell + shift) - 0.5, mark.at.y / cell - row) * cell;
    let way = vec2(0.7071, -0.7071 * side);
    let across = dot(place, way);
    let pixel = step_along(mark, way);
    var most = 0.30 * cell;
    if (thickness > 0.0) {
        most = min(most, 0.36 * thickness);
    }
    var share = 0.0;
    for (var i = -1; i <= 1; i++) {
        // The one in the middle is the longest.
        let high = most * select(0.62, 1.0, i == 0);
        let ends = stroke(place.y, -high, high, step_along(mark, vec2(0.0, 1.0)));
        share = max(share, drawn(abs(across - f32(i) * 0.085 * cell), pixel, 1.0) * ends);
    }
    return share * clamp((0.085 * cell / pixel - 1.0) / 2.0, 0.0, 1.0);
}

@fragment
fn fs_cut(in: CutOut) -> @location(0) vec4<f32> {
    let dx = dpdx(in.at);
    let dy = dpdy(in.at);
    let state = vec4(item.state.xy, item.extra.x, 0.0);
    if (in.made.x == 0.0) {
        return vec4(tinted(in.color, state, in.clip.xy), item.color.a);
    }
    let kind = i32(round(abs(in.made.x)));
    let side = sign(in.made.x);
    let mark = Mark(in.at.xy, dx.xy, dy.xy);
    let narrow = in.made.y;
    let slant = vec2(0.7071, -0.7071 * side);
    let is_layer = kind >= SHEET || kind == OTHER;
    let thickness = select(0.0, in.at.z, is_layer);

    // How many points wide the face is where it is narrow. A layer may be seen flat.
    var width = narrow / pixel_at(in.depth);
    if (thickness > 0.0) {
        width = min(width, narrow / step_along(mark, vec2(0.0, 1.0)));
    }
    width /= g.pixel.z;
    var shown = smoothstep(4.0, 8.0, width);
    // What the lines add up to where they are too close to be drawn.
    var mean = 0.10;

    var line = 0.0;
    switch kind {
        case TIMBER_ACROSS, GLUED_ACROSS: {
            let size = step_of(10.0, in.depth);
            line = end_grain(mark, side, narrow, size);
            if (kind == GLUED_ACROSS) {
                // From lamella to lamella the lines slant the other way.
                let pixel = max(abs(dx.z) + abs(dy.z), 1e-9);
                let own = floor(in.at.z);
                let way = vec2(0.7071, 0.7071 * side * (1.0 - 2.0 * abs(own - 2.0 * floor(0.5 * own))));
                let joint = ruled(in.at.z, 1.0, pixel, 1.6);
                let apart = smoothstep(9.0, 16.0, 1.0 / (pixel * g.pixel.z));
                line = mix(line, max(lines(mark, way, size), joint), apart);
            }
        }
        case TIMBER_ALONG, GLUED_ALONG: {
            line = long_grain(mark, step_of(10.0, in.depth));
            if (kind == GLUED_ALONG) {
                let pixel = max(abs(dx.z) + abs(dy.z), 1e-9);
                let apart = smoothstep(9.0, 16.0, 1.0 / (pixel * g.pixel.z));
                line = max(line, apart * ruled(in.at.z, 1.0, pixel, 2.2));
            }
        }
        case SHEET: {
            if (thickness > 0.0) {
                // Closer in a thin sheet than in a thick one.
                let size = step_of(clamp(0.25 * width, 7.0, 13.0), in.depth);
                line = lines(mark, normalize(vec2(1.0, -0.22 * side)), size);
            } else {
                line = lines(mark, vec2(slant.x, -slant.y), step_of(16.0, in.depth));
            }
        }
        case GYPSUM: {
            let size = step_of(9.0, in.depth);
            line = mix(dotted(mark, size.x), dotted(mark, 2.0 * size.x), size.y);
        }
        case INSULATION: {
            if (thickness > 0.0) {
                line = wave(mark, 0.0, 0.46 * thickness, 0.55 * thickness);
            } else {
                let size = step_of(48.0, in.depth);
                line = mix(rows_of_waves(mark, size.x), rows_of_waves(mark, 2.0 * size.x), size.y);
            }
        }
        case MINERAL: {
            let size = step_of(12.0, in.depth);
            line = mix(in_turn(mark, slant, size.x), in_turn(mark, slant, 2.0 * size.x), size.y);
        }
        case COVERING: {
            let size = step_of(12.0, in.depth);
            line = max(lines(mark, slant, size), lines(mark, vec2(slant.x, -slant.y), size));
        }
        case MEMBRANE: {
            shown = 0.0;
            mean = 0.85;
        }
        case METAL: {
            let size = step_of(16.0, in.depth);
            line = mix(in_pairs(mark, slant, size.x), in_pairs(mark, slant, 2.0 * size.x), size.y);
            shown = smoothstep(6.0, 12.0, width);
            mean = 0.85;
        }
        case GLASS: {
            let size = step_of(64.0, in.depth);
            let near = strokes(mark, side, size.x, thickness);
            line = mix(near, strokes(mark, side, 2.0 * size.x, thickness), size.y);
            mean = 0.0;
        }
        default: {
            line = lines(mark, slant, step_of(11.0, in.depth));
        }
    }
    let own = item.color.rgb;
    var fill = cut_fill(own) * (1.0 + 0.04 * side);
    var ink = cut_ink(own);
    if (item.extra.y > 1.5) {
        // Among lines alone, the pattern is lines as well, a little weaker than the edges.
        fill = ground_at(in.clip.xy);
        ink = between(own, fill, 0.25);
    }
    return vec4(mix(tinted(fill, state, in.clip.xy), ink, mix(mean, line, shown)), item.color.a);
}

