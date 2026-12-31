//! A house on the real kernel that the tests of the plans for a permit share.

use std::f64::consts::FRAC_PI_4;
use std::sync::Arc;

use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};

use super::run;

/// 15 + 160 + 15, so 190 thick.
pub const OUTER: &str = "platte 15; ständer 160; platte 15";
/// 10 + 80 + 10, so 100 thick.
pub const INNER: &str = "platte 10; ständer 80; platte 10";

/// Walls along the inner faces of a rectangle.
pub fn around(s: &mut Session, [x0, y0]: [i32; 2], [x1, y1]: [i32; 2], z: i32, more: &Value) {
    let corners = [[x0, y0, z], [x1, y0, z], [x1, y1, z], [x0, y1, z]];
    for (from, to) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        let mut wall = json!({"start": from, "end": to, "layers": OUTER});
        let own = wall.as_object_mut().unwrap();
        own.extend(more.as_object().unwrap().clone());
        run(s, "wall.create", wall);
    }
}

pub fn wall(s: &mut Session, start: [i32; 3], end: [i32; 3], storey: &str) {
    let wall = json!({"start": start, "end": end, "layers": INNER, "storey": storey});
    run(s, "wall.create", wall);
}

/// At 45 degrees with rafters of 200, their upper edge at `z` over the outline and 500 beyond it at the eaves.
pub fn roof(s: &mut Session, [x0, y0]: [i32; 2], [x1, y1]: [i32; 2], z: i32) {
    let outline = [[x0, y0, z], [x1, y0, z], [x1, y1, z], [x0, y1, z]];
    let roof = json!({"outline": outline, "pitch": FRAC_PI_4, "measure": "rafter",
        "overhang": 500});
    run(s, "roof.create", roof);
}

/// 8000 by 5000 inside and 8380 by 5380 outside. The lower walls are 2500 high and carry a floor of 240 + 22 up to 2762,
/// on which walls of 1000 stand. The rafters have their upper edge at 4000 over the outer face of the walls, so the
/// ridge is at 4000 + 5380 / 2 = 6690 and the eaves are at 4000 - 500 = 3500. An inner wall lies from 2400 to 2500.
pub fn house() -> Session {
    let mut s = lower_house();
    upper_walls(&mut s);
    roof(&mut s, [-190, -190], [8190, 5190], 4000);
    run(
        &mut s,
        "roof.frame",
        json!({"roof": 1, "rafter_height": 200}),
    );
    s
}

pub fn upper_walls(s: &mut Session) {
    let upper = json!({"storey": "OG", "height": 1000});
    around(s, [0, 0], [8000, 5000], 2762, &upper);
}

/// The lower walls with their openings and the floor on them.
pub fn lower_house() -> Session {
    let mut s = Session::new(Arc::new(KernelGeometry));
    around(&mut s, [0, 0], [8000, 5000], 0, &json!({"storey": "EG"}));
    wall(&mut s, [0, 2500, 0], [8000, 2500, 0], "EG");
    for opening in [
        json!({"wall": 1, "position": 3000, "width": 2000}),
        json!({"wall": 5, "position": 3700, "width": 900, "height": 2000, "kind": "door"}),
        json!({"wall": 1, "position": 6500, "width": 1000, "height": 2100, "kind": "door"}),
    ] {
        run(&mut s, "wall.opening", opening);
    }
    run(&mut s, "floor.create", json!({}));
    s
}
