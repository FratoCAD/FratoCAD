// Numbers by chance and what else the patterns, the cut faces and the foam share.
//
// Chance costs time. So it comes from few cells, slow bends are sums of waves, and what is too fine to be
// seen is not computed.

// A number from 0 to 1 for a cell, always the same.
fn chance(cell: vec2<f32>, seed: f32) -> f32 {
    let at = vec2<u32>(vec2<i32>(cell));
    var h = (at.x * 0x8da6b343u) ^ (at.y * 0xd8163841u) ^ (u32(seed) * 0xcb1ab31fu);
    h = (h ^ (h >> 15u)) * 0x2c1b3c6du;
    return f32((h ^ (h >> 13u)) & 0xffffu) / 65535.0;
}

// More numbers from 0 to 1 out of one.
fn more(share: f32) -> vec4<f32> {
    return fract(share * vec4(17.31, 41.77, 97.13, 211.7));
}

// Smooth from cell to cell, between -0.5 and 0.5.
fn drift(at: vec2<f32>, seed: f32) -> f32 {
    let cell = floor(at);
    let part = smoothstep(vec2(0.0), vec2(1.0), at - cell);
    let low = mix(chance(cell, seed), chance(cell + vec2(1.0, 0.0), seed), part.x);
    let high = mix(chance(cell + vec2(0.0, 1.0), seed), chance(cell + 1.0, seed), part.x);
    return mix(low, high, part.y) - 0.5;
}

// How much is left of a pattern of this size where a pixel is `pixel` wide.
fn visible(size: f32, pixel: f32) -> f32 {
    return 1.0 - smoothstep(0.3, 1.0, pixel / size);
}

// A place on a body: where it is and what the next pixels to the right and below add to it.
struct Spot {
    p: vec3<f32>,
    dx: vec3<f32>,
    dy: vec3<f32>,
    n: vec3<f32>,
    seed: f32,
};
