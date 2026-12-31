// What things are made of: patterns computed for the place on the body, without any image. They lie in the
// body and not on its faces: a timber is cut out of a trunk whose heart runs along it, so its sides show
// the grain, an end shows the rings, and a slanting cut shows what the saw would lay open.
//
// Every pattern has a size in millimetres and fades to its mean before that falls below a pixel, so that
// nothing swims far away and the colour stays the same from near to far.

const TIMBER: f32 = 1.0;   // grain along x
const GLUED: f32 = 2.0;    // the same, from boards one above the other along z
const PLANKS: f32 = 3.0;   // the same, from boards side by side along y

// What is computed once for all of them stands once in the code: on Direct3D 12 every call is a copy, and a long
// program is slow to make when the application starts.
//
// These lie in the body as its shape and place say (`axes_of` in `render/matter.rs`): along, up and through it.
const STRANDS: u32 = 4u;   // large strands
const BOARD: u32 = 5u;     // a sheet or a block without a direction
const WOOL: u32 = 6u;      // soft fibres in lying layers
const FELT: u32 = 7u;      // short fibres crosswise, dense
const BEADS: u32 = 8u;     // foam of beads
const FOAM: u32 = 9u;      // fine and even foam
const BRICK: u32 = 10u;    // courses of bricks
const SANDLIME: u32 = 11u; // courses of calcium silicate blocks
const AERATED: u32 = 12u;  // courses of large blocks with thin joints
const VENEER: u32 = 13u;   // peeled veneer on the face, plies at the edge
const CHIPS: u32 = 14u;    // small chips
const CROSS: u32 = 15u;    // layers of boards, every second one crosswise
const CONCRETE: u32 = 16u; // soft clouds and few pores
const PLASTER: u32 = 17u;  // grains of sand
const GRAVEL: u32 = 18u;   // loose stones
const GYPSUM_BOARD: u32 = 19u;   // smooth paper, a grainy core

// The size of a pixel along a direction of the body.
fn reach(spot: Spot, way: vec3<f32>) -> f32 {
    return abs(dot(spot.dx, way)) + abs(dot(spot.dy, way));
}

// How dark the wood of a trunk is, 0 as a mean. The heart is given across the grain; `end` is 1 where the
// fibres are cut and 0 along them.
fn grain(spot: Spot, heart: vec2<f32>, end: f32) -> f32 {
    const YEAR: f32 = 5.6;    // the usual width of a ring
    const DARK: f32 = 0.33;   // the mean of `late`
    let p = spot.p;
    let turn = 6.2832 * more(fract(spot.seed * 0.0618034));
    // No tree grows straight or round, and no year is like the other.
    let bend = 26.0 * sin(p.x / vec2(610.0, 530.0) + turn.xy) + 11.0 * sin(p.x / vec2(233.0, 187.0) + turn.zw);
    let off = p.yz - heart - bend;
    let far = max(length(off), 1e-3);
    let dent = 2.6 * sin(p.x / 121.0 + off.x / 19.0 + turn.y) * sin(p.x / 173.0 + off.y / 23.0 + turn.x);
    let even = (far + dent) / YEAR;
    let swell = vec2(0.31, 0.83);
    let ring = even + dot(sin(even * swell + turn.zy), vec2(1.7, 0.45));
    // How far a pixel goes across the rings. Where it lies along one, that bends away under it.
    let size = length(spot.dx.yz) + length(spot.dy.yz);
    let pixel = reach(spot, vec3(0.08, off / far)) + 0.5 * size * size / far;
    let rings = pixel / YEAR * (1.0 + dot(cos(even * swell + turn.zy) * swell, vec2(1.7, 0.45)));
    var tone = 0.0;
    if (rings < 0.6) {
        // Darker towards the end of a year, and light at once when the next begins.
        let part = fract(ring);
        let late = smoothstep(0.30, 0.88, part) * (1.0 - smoothstep(0.90, 1.0, part)) - DARK;
        tone = 0.85 * late * (1.0 - smoothstep(0.22, 0.6, rings));
    }
    tone += 0.27 * sin(ring * 0.61 + turn.w) * sin(ring * 0.23 + turn.x) * (1.0 - smoothstep(0.8, 2.4, rings));
    let flat = vec3(0.0, abs(spot.n.z), abs(spot.n.y));
    let width = reach(spot, flat);
    if (end < 0.99 && width < 16.0) {
        let across = dot(p, flat);
        var fibres = 0.45 * drift(vec2(p.x / 900.0, across / 16.0), spot.seed + 7.0) * visible(16.0, width);
        if (width < 1.7) {
            fibres += 0.5 * drift(vec2(p.x / 130.0, across / 1.7), spot.seed + 6.0) * visible(1.7, width);
        }
        tone += fibres * (1.0 - end);
    }
    return tone;
}

// Wood from boards of this width that lie beside each other: every board has a tree of its own. `first` is the
// number of the board in the middle of the body.
fn boards(at: Spot, width: f32, first: f32, upright: bool, end: f32) -> f32 {
    var spot = at;
    let place = select(spot.p.y, spot.p.z, upright) / width + first;
    let board = floor(place);
    let inside = (place - board - 0.5) * width;
    let own = chance(vec2(board, 3.0), at.seed);
    let shares = more(own);
    spot.seed = floor(own * 65535.0);
    // Boards are sawn flat: the heart lies below or above them.
    let below = select(-1.0, 1.0, shares.x > 0.5) * (30.0 + 90.0 * shares.y);
    let heart = vec2(50.0 * (shares.z - 0.5), below);
    if (upright) {
        spot.p.z = inside;
    } else {
        spot.p.y = inside;
    }
    let pixel = reach(at, select(vec3(0.0, 1.0, 0.0), vec3(0.0, 0.0, 1.0), upright));
    let from_joint = 0.5 * width - abs(inside);
    let line = (1.0 - smoothstep(0.3, 0.3 + max(pixel, 0.4), from_joint)) * min(1.0, 0.8 / max(pixel, 0.1));
    return grain(spot, heart, end) + 0.5 * (shares.w - 0.5) * visible(width, pixel) + 0.9 * line;
}

// Cosine and sine of the directions of the four layers.
fn strand_way(layer: i32) -> vec2<f32> {
    switch layer {
        case 0: { return vec2(0.989, 0.149); }
        case 1: { return vec2(0.878, -0.479); }
        case 2: { return vec2(0.622, 0.783); }
        default: { return vec2(0.362, -0.932); }
    }
}

// Strands of this width and length lie crosswise in layers. The one that is seen is the topmost of four:
// how dark it is, and the place on it.
fn strands(spot: Spot, width: f32, long: f32) -> vec3<f32> {
    let size = max(length(spot.dx.xy), length(spot.dy.xy));
    if (size > 1.2 * width) {
        return vec3(0.0);
    }
    var top = -1.0;
    var place = vec2(0.0);
    for (var k = 0; k < 4; k++) {
        let way = strand_way(k);
        let at = vec2(dot(spot.p.xy, way), dot(spot.p.xy, vec2(-way.y, way.x)));
        let row = floor(at.y / width);
        let cell = vec2(floor(at.x / long + 7.0 * fract(row * 0.618034)), row);
        let height = chance(cell, spot.seed + f32(k));
        if (height > top) {
            top = height;
            place = at;
        }
    }
    return vec3((more(top).x - 0.5) * (1.0 - smoothstep(0.3, 1.2, size / width)), place);
}

// How much of a pixel lies on bars, of which one begins at every whole number and takes this share of the way to
// the next. `width` is that of the pixel. The mean stays the share, and is all that is left of many bars in a pixel.
fn bars(at: f32, share: f32, width: f32) -> f32 {
    let wide = max(width, 0.004);
    let ends = vec2(at - 0.5 * wide, at + 0.5 * wide);
    let sums = floor(ends) * share + min(fract(ends), vec2(share));
    return mix((sums.y - sums.x) / wide, share, smoothstep(0.6, 1.2, width));
}

// One of the three axes of a body.
fn axis(number: u32) -> vec3<f32> {
    return vec3(f32(number == 0u), f32(number == 1u), f32(number == 2u));
}

// The same place seen along, up and through the body. `axes` is the number of the first and three times that of the
// second.
fn laid(spot: Spot, axes: u32, middle: vec3<f32>) -> Spot {
    let along = axis(axes % 3u);
    let up = axis(axes / 3u);
    let turn = transpose(mat3x3(along, up, vec3(1.0) - along - up));
    return Spot(turn * (spot.p + middle), turn * spot.dx, turn * spot.dy, turn * spot.n, spot.seed);
}

// A place on a face and the size of a pixel there. `on_side` is 1 at the narrow sides of a sheet.
struct Flat {
    at: vec2<f32>,
    pixel: vec2<f32>,
    on_side: f32,
};

fn flat_of(spot: Spot) -> Flat {
    // Not quite alike, so that a face at 45 degrees does not waver between two of them.
    let n = abs(spot.n) * vec3(1.0, 1.03, 1.06);
    let size = abs(spot.dx) + abs(spot.dy);
    if (n.z > max(n.x, n.y)) {
        return Flat(spot.p.xy, size.xy, 0.0);
    }
    if (n.y > n.x) {
        return Flat(spot.p.xz, size.xz, 1.0);
    }
    return Flat(spot.p.yz, size.yz, 1.0);
}

// Soft spots, `how`: their size on the face and how strong they are.
fn spots(at: vec2<f32>, pixel: vec2<f32>, how: vec3<f32>, seed: f32) -> f32 {
    let share = max(pixel.x / how.x, pixel.y / how.y);
    if (share >= 1.0 || how.z == 0.0) {
        return 0.0;
    }
    return how.z * drift(at / how.xy, seed) * (1.0 - smoothstep(0.3, 1.0, share));
}

// Beads, or with `uneven` 1 stones, of this size in rows, none quite in its place and none quite as light as the next, with dark
// gaps between them.
fn beads(at: vec2<f32>, pixel: f32, size: f32, uneven: f32, seed: f32) -> f32 {
    let gaps = mix(0.273, 0.300, uneven); // the mean of `gap`
    if (pixel > size) {
        return 0.0;
    }
    let high = at.y / (0.866 * size);
    let row = floor(high);
    let wide = at.x / size + fract(0.5 * row);
    let own = chance(vec2(floor(wide), row), seed);
    let shares = more(own);
    let off = vec2(wide - floor(wide), 0.866 * (high - row)) - vec2(0.5, 0.433) - (0.16 + 0.14 * uneven) * (shares.xy - 0.5);
    let gap = smoothstep(0.34, 0.58, length(off) * (1.0 + 0.5 * uneven * (shares.w - 0.5))) - gaps;
    return (0.8 * gap + (0.35 + 0.65 * uneven) * (shares.z - 0.5)) * visible(size, pixel);
}

// A small hole here and there.
fn small_holes(at: vec2<f32>, pixel: f32, seed: f32) -> f32 {
    const EACH: f32 = 19.0;
    if (pixel > 1.8) {
        return 0.0;
    }
    let cell = floor(at / EACH);
    let shares = more(chance(cell, seed));
    let size = select(0.0, 0.8 + 1.4 * shares.z, shares.w > 0.6);
    let far = length(at - EACH * (cell + 0.2 + 0.6 * shares.xy));
    return 1.1 * (1.0 - smoothstep(size - 0.3, size + max(pixel, 0.3), far)) * step(0.1, size) * visible(1.8, pixel);
}

// Stones in courses, every second one shifted by half a stone. The pattern is a solid one: each side of a wall shows
// the joints that meet it. `each` is a stone with its joints along, up and through the wall, `joint` their share of
// it, `ink` how dark the mortar is and how much the stones differ.
fn masonry(spot: Spot, each: vec3<f32>, joint: vec3<f32>, ink: vec2<f32>) -> f32 {
    let pixel = (abs(spot.dx) + abs(spot.dy)) / each;
    // A little below the face, or rounding would choose the stone where a face lies between two of them.
    let stone = (spot.p - 3.0 * spot.n) / each;
    let row = floor(stone.y);
    let shift = vec3(fract(0.5 * row), 0.0, 0.0);
    let own = floor(stone + shift);
    let at = spot.p / each + shift;
    // A face that lies in a joint does not show it.
    let meets = 1.0 - smoothstep(vec3(0.8), vec3(0.95), abs(spot.n));
    // Stones that are shifted lose their upright joints with the courses.
    let clear = visible(1.0, pixel.y);
    let shares = joint * meets;
    let level = bars(at.y, joint.y, pixel.y) * meets.y;
    let upright = mix(shares.x, bars(at.x, joint.x, pixel.x) * meets.x, clear);
    let within = bars(at.z, joint.z, pixel.z) * meets.z;
    let free = (1.0 - level) * (1.0 - upright) * (1.0 - within);
    let usual = (1.0 - shares.x) * (1.0 - shares.y) * (1.0 - shares.z);
    let tone = chance(vec2(own.x + 157.0 * own.z, own.y), spot.seed) - 0.5;
    return ink.x * (usual - free) + ink.y * tone * clear * visible(1.0, pixel.x);
}

// Of everything that has a pattern of its own besides wood: how dark it is, 0 as a mean.
fn of_kind(kind: u32, spot: Spot) -> f32 {
    let face = flat_of(spot);
    let pixel = max(face.pixel.x, face.pixel.y);
    // Three layers of soft spots, from the large ones, which are still seen from far away, to the fine ones.
    // What else there is: beads of a size, strands of a width, flames of veneer.
    var bead = 0.0;
    var strand = 0.0;
    var flames = 0.0;
    var large = vec3(300.0, 300.0, 0.0);
    var usual = vec3(30.0, 30.0, 0.0);
    var fine = vec3(3.0, 3.0, 0.0);
    var at = face.at;
    var fibre = face.at;
    var other = face.at;
    var tone = 0.0;
    switch kind {
        case STRANDS: {
            strand = 24.0 * (1.0 - face.on_side);
            fine = vec3(2.2, 2.2, 0.35 * face.on_side);
        }
        case BOARD: {
            fine = vec3(2.2, 2.2, 0.35);
        }
        case WOOL: {
            at.y += 9.0 * sin(at.x / 83.0 + spot.seed) + 4.0 * sin(at.x / 31.0 + at.y / 57.0);
            fibre = at;
            other = at;
            let thick = 1.0 - 0.5 * face.on_side;
            large = vec3(230.0, 52.0 * thick, 1.2);
            usual = vec3(80.0, 13.0 * thick, 1.4);
            fine = vec3(38.0, 4.0, 1.1);
        }
        case FELT: {
            // Fibres that cross each other.
            fibre = vec2(at.x + 0.7 * at.y, at.y - 0.7 * at.x);
            large = vec3(75.0, 48.0, 0.55);
            other = vec2(at.x - 1.1 * at.y, at.y + 1.1 * at.x);
            usual = vec3(34.0, 4.2, 0.9);
            fine = vec3(24.0, 2.6, 0.9);
        }
        case BEADS: {
            large = vec3(60.0, 60.0, 0.22);
            bead = 6.0;
        }
        case FOAM: {
            fine = vec3(1.6, 1.6, 0.45);
        }
        case VENEER: {
            if (face.on_side < 0.5) {
                // Peeled from the trunk: wide flames along the sheet.
                large = vec3(900.0, 170.0, 0.0);
                flames = 0.42;
                usual = vec3(420.0, 45.0, 0.5);
                fine = vec3(110.0, 1.7, 0.5);
            } else {
                // Plies of 3 mm, along and across by turns.
                tone = 1.1 * (bars(at.y / 6.0, 0.5, face.pixel.y / 6.0) - 0.5);
                fine = vec3(14.0, 0.8, 0.4);
            }
        }
        case CHIPS: {
            if (face.on_side < 0.5) {
                strand = 5.0;
                usual = vec3(38.0, 38.0, 0.45);
            } else {
                fine = vec3(5.0, 1.6, 1.0);
            }
        }
        case CONCRETE: {
            large = vec3(430.0, 330.0, 1.0);
            usual = vec3(120.0, 90.0, 0.7);
            fine = vec3(2.6, 2.6, 0.3);
            tone = small_holes(at, pixel, spot.seed);
        }
        case PLASTER: {
            large = vec3(260.0, 200.0, 0.2);
            usual = vec3(8.0, 7.0, 0.4);
            fine = vec3(2.3, 2.3, 0.8);
        }
        case GRAVEL: {
            large = vec3(150.0, 150.0, 0.3);
            bead = 26.0;
            fine = vec3(5.0, 5.0, 0.4);
        }
        case GYPSUM_BOARD: {
            if (face.on_side < 0.5) {
                usual = vec3(90.0, 60.0, 0.12);
                fine = vec3(9.0, 1.6, 0.12);
            } else {
                usual = vec3(7.0, 5.0, 0.4);
                fine = vec3(1.7, 1.7, 0.9);
            }
        }
        default: {
            // Public standard sizes with their joints, see the spec.
            var each = vec3(250.0, 250.0 / 3.0, 125.0);
            var joint = vec3(0.04, 0.144, 0.08);
            var ink = vec2(-1.8, 1.1);
            if (kind == SANDLIME) {
                each = vec3(500.0, 250.0, 250.0);
                joint = vec3(0.008, 0.048, 0.008);
                ink = vec2(2.0, 0.6);
            } else if (kind == AERATED) {
                each = vec3(625.0, 250.0, 1000.0);
                joint = vec3(0.004, 0.012, 0.0);
                ink = vec2(3.4, 0.7);
            }
            tone = masonry(spot, each, joint, ink);
            fine = vec3(3.2, 3.2, 0.35);
        }
    }
    if (strand > 0.0) {
        let top = strands(spot, strand, select(15.0, 105.0, strand > 9.0));
        tone = top.x * select(0.8, 1.0, strand > 9.0);
        fibre = top.yz;
        fine = vec3(60.0, 1.6, 0.6);
    }
    if (bead > 0.0) {
        // The rows of stones are bent until they are none.
        let uneven = f32(bead > 9.0);
        let bent = 6.0 * sin(at.yx / vec2(17.0, 13.0)) + 9.0 * sin(at.yx / vec2(41.0, 53.0) + 1.0);
        tone = beads(at + uneven * bent, pixel, bead, uneven, spot.seed);
    }
    let soft = spots(at, face.pixel, vec3(large.xy, large.z + flames), spot.seed + 1.0);
    tone += (1.0 - f32(flames > 0.0)) * soft;
    if (flames > 0.0) {
        let wide = face.pixel.y / 13.0 + face.pixel.x / 90.0;
        let bend = 9.0 / flames * soft + 0.5 * sin(at.x / 310.0 + spot.seed);
        tone += flames * sin(6.2832 * (at.y / 60.0 + bend)) * (1.0 - smoothstep(0.3, 1.0, wide));
    }
    tone += spots(other, select(face.pixel, vec2(pixel), kind == FELT), usual, spot.seed + 2.0);
    return tone + spots(fibre, vec2(pixel), fine, spot.seed + 4.0);
}

// The colour of a place on a body, `matter`: kind and, 32 times, how it lies in the body; seed; and two numbers:
// where the heart of a timber lies; for layers of boards how thick one is and which one is in the middle; for all
// others the middle of the body.
fn made_of(color: vec3<f32>, spot: Spot, matter: vec4<f32>, strength: f32) -> vec3<f32> {
    let code = u32(matter.x + 0.5);
    let kind = code % 32u;
    var tone = 0.0;
    if (PATTERNS == OF_OTHERS) {
        tone = of_kind(kind, laid(spot, code / 32u, vec3(0.0, matter.zw)));
        let is_grey = kind >= BEADS && kind != VENEER && kind != CHIPS;
        let tint = select(vec3(0.20, 0.26, 0.36), vec3(0.26, 0.26, 0.28), is_grey);
        return mix(color, color * (1.0 - tone * tint), strength);
    }
    var wood = spot;
    var width = 140.0;
    var first = 0.0;
    if (kind == CROSS) {
        wood = laid(spot, code / 32u, vec3(0.0));
        let size = abs(wood.dx.z) + abs(wood.dy.z);
        let through = wood.p.z / matter.z + matter.w;
        let layer = max(floor(through - 0.02 * wood.n.z), 0.0);
        wood.seed += layer;
        if (fract(0.5 * layer) > 0.25) {
            wood = Spot(wood.p.yxz, wood.dx.yxz, wood.dy.yxz, wood.n.yxz, wood.seed);
        }
        // The glue between two of them.
        let share = 0.8 / matter.z;
        let meets = 1.0 - smoothstep(0.8, 0.95, abs(wood.n.z));
        tone = 0.9 * meets * (bars(through + 0.5 * share, share, size / matter.z) - share);
    }
    let end = smoothstep(0.45, 0.85, abs(wood.n.x));
    if (matter.x < TIMBER + 0.5) {
        tone = grain(spot, matter.zw, end);
    } else {
        let is_glued = matter.x < GLUED + 0.5;
        if (is_glued) {
            width = matter.z;
            first = matter.w;
        }
        tone += boards(wood, width, first, is_glued, end);
    }
    // No two timbers are of quite the same colour.
    let own = 1.0 + 0.12 * (fract(matter.y * 0.618034) - 0.5);
    let made = color * own * (1.0 - tone * vec3(0.26, 0.36, 0.50));
    // Cut fibres take the light in. In layers by turns the others give it back, but for one that is more.
    let dark = select(end, 1.3 * end - 0.5 * (1.0 - abs(wood.n.z)), kind == CROSS);
    return mix(color, made * (1.0 - dark * vec3(0.13, 0.17, 0.22)), strength);
}
