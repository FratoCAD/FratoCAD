#![allow(clippy::unwrap_used, clippy::indexing_slicing)] // test helpers

//! Renders offscreen. Every Windows has a graphics adapter for it, if only the one in software.

use std::ops::Range;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use frato_geom::{DVec2, DVec3, Frame, Mesh, PlaneText};
use frato_viewport::primitives::{box_mesh, cylinder_mesh};
use frato_viewport::{
    Aid, AidColor, AidShape, Camera, Caption, DisplayMode, Filling, GpuContext, Highlight,
    LineStyle, Marker, Material, Part, Projection, RenderView, Renderer, Scene, SceneItem, Section,
    Shading, SnapQuery, StandardView, Target, TargetQuery, Theme, snap,
};

const SIZE: [u32; 2] = [320, 240];

/// The renderer is made once for all tests.
static STUDIO: Mutex<Option<(Renderer, String)>> = Mutex::new(None);

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn add_box(scene: &mut Scene, id: u64, min: DVec3, max: DVec3, color: [f32; 3]) {
    let mesh = Arc::new(box_mesh(min, max));
    scene.insert(SceneItem::new(id, mesh, Frame::WORLD, color));
}

struct Picture(Vec<u8>);

impl Picture {
    fn pixel(&self, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * SIZE[0] + x) * 4) as usize;
        [self.0[i], self.0[i + 1], self.0[i + 2]]
    }

    fn pixels(&self, x: Range<u32>, y: Range<u32>) -> Vec<[u8; 3]> {
        let row = |y| x.clone().map(move |x| self.pixel(x, y));
        y.flat_map(row).collect()
    }
}

/// From the front, one pixel is one millimetre and the origin is in the middle, so the world point
/// (x, z) is seen at the pixel (160 + x, 120 - z).
fn from_the_front() -> Camera {
    let mut camera = Camera {
        projection: Projection::Parallel,
        target: DVec3::ZERO,
        ..Camera::default()
    };
    camera.set_view(StandardView::Front);
    camera.distance /= camera.pixel_size_at_target(f64::from(SIZE[1]));
    camera
}

/// A way to show the model, whether shaded bodies have lines along their edges, and whether hidden ones are
/// dashed.
#[derive(Debug, Clone, Copy)]
struct Way(DisplayMode, bool, bool);

const EDGES: Way = Way(DisplayMode::Material, true, false);
const FACES: Way = Way(DisplayMode::Material, false, false);
const WIRES: Way = Way(DisplayMode::Wireframe, true, false);
const PAPER: Way = Way(DisplayMode::Paper, true, false);
const DASHED: Way = Way(DisplayMode::Paper, true, true);

/// The picture of a scene from the front in the dark theme, without the grid.
fn picture(scene: &Scene, display: Way) -> Option<Picture> {
    picture_from(&from_the_front(), scene, display)
}

fn picture_from(camera: &Camera, scene: &Scene, display: Way) -> Option<Picture> {
    Shot::default().take(camera, scene, display)
}

/// What is unusual about a picture.
struct Shot {
    hovered: Option<u64>,
    theme: Theme,
    shading: Shading,
}

impl Default for Shot {
    fn default() -> Self {
        Self {
            hovered: None,
            theme: Theme::dark(),
            shading: Shading::default(),
        }
    }
}

impl Shot {
    fn take(&self, camera: &Camera, scene: &Scene, display: Way) -> Option<Picture> {
        let mut studio = STUDIO.lock().unwrap_or_else(PoisonError::into_inner);
        if studio.is_none() {
            let gpu = GpuContext::headless().unwrap();
            *studio = Some((Renderer::new(&gpu.device, &gpu.queue), gpu.adapter_name));
        }
        let (renderer, _) = studio.as_mut().unwrap();
        let Way(display, edges, hidden) = display;
        renderer.set_shading(Shading {
            edges,
            hidden,
            ..self.shading
        });
        renderer.render(
            scene,
            &RenderView {
                camera,
                size: SIZE,
                display,
                theme: &self.theme,
                hovered: self.hovered,
                grid: false,
                work_plane: None,
                pixels_per_point: 1.0,
            },
        );
        let (data, size) = renderer.read_rgba().unwrap();
        assert_eq!(size, SIZE);
        Some(Picture(data))
    }
}

fn close(a: [u8; 3], b: [u8; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 3)
}

/// How many pixels have a colour.
fn count(pixels: &[[u8; 3]], color: [u8; 3]) -> usize {
    pixels.iter().filter(|pixel| close(**pixel, color)).count()
}

/// Two colours laid over each other with this share of the upper one, mixed as light.
fn over(upper: [u8; 3], lower: [u8; 3], share: f64) -> [u8; 3] {
    let light = |c: u8| (f64::from(c) / 255.0 + 0.055).powf(2.4) / 1.055f64.powf(2.4);
    std::array::from_fn(|i| {
        let mixed = light(upper[i]) * share + light(lower[i]) * (1.0 - share);
        ((mixed.powf(1.0 / 2.4) * 1.055 - 0.055) * 255.0).round() as u8
    })
}

/// Black here means that the draw of the ground did not arrive, or not at every corner.
#[test]
fn the_ground_of_the_window_fills_the_picture() {
    let light = Shot {
        theme: Theme::light(),
        ..Shot::default()
    };
    let (top, bottom) = (light.theme.background_top, light.theme.background_bottom);
    // On paper nothing is drawn for it: the picture begins with that colour.
    for (way, top, bottom) in [(FACES, top, bottom), (PAPER, [0xff; 3], [0xff; 3])] {
        let picture = light.take(&from_the_front(), &Scene::new(), way).unwrap();
        for x in [0, 160, 319] {
            let (first, last) = (picture.pixel(x, 0), picture.pixel(x, 239));
            assert!(close(first, top), "{way:?} at {x}: {first:?}");
            assert!(close(last, bottom), "{way:?} at {x}: {last:?}");
        }
    }
}

const RED: [f32; 3] = [0.9, 0.2, 0.2];
const GREEN: [f32; 3] = [0.1, 0.8, 0.2];

#[test]
fn a_solid_is_drawn_before_the_background() {
    let mut scene = Scene::new();
    add_box(
        &mut scene,
        1,
        v(-50.0, 0.0, -50.0),
        v(50.0, 100.0, 50.0),
        RED,
    );
    let Some(shaded) = picture(&scene, FACES) else {
        return;
    };
    let middle = shaded.pixel(160, 120);
    assert!(middle[0] > middle[1] + 40, "red expected, got {middle:?}");
    let beside = shaded.pixel(3, 3);
    assert!(beside[0] < 60 && beside[2] < 60, "got {beside:?}");
    // In wireframe there is only the background between the edges.
    let wire = picture(&scene, WIRES).unwrap();
    assert!(close(wire.pixel(160, 120), wire.pixel(20, 120)));
}

#[test]
fn a_cut_timber_is_filled_and_hatched_and_hides_what_is_in_it() {
    // A timber from y 0 to 100, cut at y = 50. One bolt starts behind the cut, the other one goes
    // through it. Both lie along Y with a radius of 10.
    let mut scene = Scene::new();
    add_box(
        &mut scene,
        1,
        v(-100.0, 0.0, -80.0),
        v(100.0, 100.0, 80.0),
        RED,
    );
    let bolt = Arc::new(cylinder_mesh(10.0, 40.0, 24));
    for (id, x, y) in [(1, -50.0, 95.0), (2, 50.0, 60.0)] {
        // Local Z runs along -Y: X x Z = -Y.
        let frame = Frame::new(v(x, y, 0.0), DVec3::X, DVec3::Z).unwrap();
        scene.insert_part(Part::new(id, 1, Arc::clone(&bolt), frame, GREEN));
    }
    scene.set_section(Section::new(v(0.0, 50.0, 0.0), -DVec3::Y));
    let Some(cut) = picture(&scene, EDGES) else {
        return;
    };
    // The fill is a paler shade of the red and covers most of the face. The rest are lines of about a pixel,
    // softened at both sides, every 8 to 16 pixels.
    let face = cut.pixels(80..190, 50..190);
    let some = face.iter().step_by(97);
    let fill = *some.max_by_key(|p| count(&face, **p)).unwrap();
    assert!(fill[0] > fill[1] + 40, "{fill:?} is no red");
    let filled = count(&face, fill) as f64 / face.len() as f64;
    assert!((0.6..0.95).contains(&filled), "filled {filled}");
    let darkest = face.iter().map(|p| brightness(*p)).fold(255.0, f64::min);
    assert!(darkest < 0.65 * brightness(fill), "{darkest} on {fill:?}");
    let green = |pixel: &[u8; 3]| pixel[1] > pixel[0] + 40;
    let hidden = cut.pixels(100..120, 110..130);
    assert!(!hidden.iter().any(green), "the bolt behind the cut shows");
    // The cut bolt has its own colour, darker and without hatching.
    let bolt = cut.pixels(206..214, 116..124);
    assert!(bolt.iter().all(green), "{:?}", bolt.first());
    // Beside the timber nothing has changed.
    assert!(cut.pixel(20, 120)[0] < 60);
}

/// Blocks of 200 x 200 x 120 mm, one pixel for a millimetre, all of one colour and cut in the middle. What differs is the
/// pattern alone.
#[test]
fn every_material_has_a_cut_face_of_its_own() {
    let shown = |filling, id, along: DVec3, thick: f64| {
        let mut scene = Scene::new();
        // X of the body runs into the picture or to the right; Z, across the layer, always up.
        let frame = Frame::new(DVec3::ZERO, along, DVec3::Z.cross(along)).unwrap();
        let half = v(100.0, 100.0, thick / 2.0);
        let mesh = Arc::new(box_mesh(-half, half));
        scene.insert(SceneItem {
            filling,
            ..SceneItem::new(id, mesh, frame, [0.8, 0.65, 0.45])
        });
        scene.set_section(Section::new(DVec3::ZERO, -DVec3::Y));
        picture(&scene, FACES)
    };
    let (across, along) = (DVec3::Y, DVec3::X);
    use Filling::*;
    let mut faces: Vec<(String, Picture)> = Vec::new();
    for filling in [
        Timber, Glued, Sheet, Gypsum, Insulation, Mineral, Covering, Membrane, Metal, Glass, Other,
    ] {
        let Some(face) = shown(filling, 2, across, 120.0) else {
            return;
        };
        faces.push((format!("{filling:?}"), face));
    }
    for filling in [Timber, Glued] {
        let face = shown(filling, 2, along, 120.0).unwrap();
        let [level, upright, _] = texture(&face, 120..200, 85..155);
        assert!(upright > 4.0 * level, "{filling:?}: {level} {upright}");
        faces.push((format!("{filling:?} along the grain"), face));
    }
    let inside = |face: &Picture| face.pixels(114..206, 79..161);
    for (i, (name, face)) in faces.iter().enumerate() {
        for (other_name, other) in faces.iter().skip(i + 1) {
            let (face, other) = (inside(face), inside(other));
            let pairs = face.iter().zip(&other);
            let differ = pairs.filter(|(a, b)| (brightness(**a) - brightness(**b)).abs() > 12.0);
            let share = differ.count() as f64 / face.len() as f64;
            assert!(share > 0.03, "{name} and {other_name}: {share}");
        }
    }
    // The narrowest difference is that of glued timber cut lengthwise: two joints in 82 rows of pixels.
    // Two of one material side by side: the lines slant to different sides.
    for filling in [Timber, Sheet, Mineral, Metal, Other] {
        let [one, two] = [2, 3].map(|id| inside(&shown(filling, id, across, 120.0).unwrap()));
        let pairs = one.iter().zip(&two);
        let differ = pairs.filter(|(a, b)| (brightness(**a) - brightness(**b)).abs() > 12.0);
        assert!(differ.count() * 20 > one.len(), "{filling:?}");
    }
    // Four pixels have no room for a pattern: one tone, and that of metal is dark.
    let thin = |filling| {
        let face = shown(filling, 2, along, 4.0).unwrap();
        let row: Vec<f64> = (120..200).map(|x| brightness(face.pixel(x, 120))).collect();
        let (low, high) = row.iter().fold((255.0_f64, 0.0_f64), |(low, high), b| {
            (low.min(*b), high.max(*b))
        });
        assert!(high - low < 2.0, "{filling:?}: {low} to {high}");
        high
    };
    let tones = [Sheet, Insulation, Metal].map(thin);
    assert!(
        tones[2] < 0.7 * tones[0] && tones[1] > 0.9 * tones[0],
        "{tones:?}"
    );
}

#[test]
fn a_ghost_lets_through_what_is_behind_it() {
    let mut scene = Scene::new();
    add_box(
        &mut scene,
        1,
        v(-60.0, 0.0, -60.0),
        v(60.0, 10.0, 60.0),
        RED,
    );
    let Some(before) = picture(&scene, FACES) else {
        return;
    };
    add_box(
        &mut scene,
        2,
        v(-40.0, 50.0, -40.0),
        v(100.0, 60.0, 40.0),
        GREEN,
    );
    scene.set_visible(1, false);
    let behind = picture(&scene, FACES).unwrap();
    scene.set_visible(1, true);
    scene.set_ghost(1, true);
    let both = picture(&scene, FACES).unwrap();
    let expected = over(before.pixel(160, 120), behind.pixel(160, 120), 0.22);
    assert!(close(both.pixel(160, 120), expected), "{expected:?}");
    // Where the ghost ends the other one is as it was.
    assert_eq!(both.pixel(240, 120), behind.pixel(240, 120));
}

#[test]
fn hidden_lines_are_left_out_or_dashed_on_paper() {
    // The upper edges of the boxes 2 and 3 run at z = 20.5, in the middle of a row of pixels, one
    // behind the other, and behind the first box from x -60 to 60. They begin 7 mm apart.
    let mut scene = Scene::new();
    add_box(
        &mut scene,
        1,
        v(-60.0, 0.0, -60.0),
        v(60.0, 10.0, 60.0),
        RED,
    );
    add_box(
        &mut scene,
        2,
        v(-100.0, 50.0, -20.0),
        v(100.0, 60.0, 20.5),
        GREEN,
    );
    add_box(
        &mut scene,
        3,
        v(-93.0, 70.0, -20.0),
        v(93.0, 80.0, 20.5),
        GREEN,
    );
    // A round post: its two sides are no edges, but it needs them as an outline.
    let post = Arc::new(cylinder_mesh(10.0, 60.0, 48));
    let foot = Frame::new(v(130.5, 0.0, -30.0), DVec3::X, DVec3::Y).unwrap();
    scene.insert(SceneItem::new(4, post, foot, RED));
    let Some(removed) = picture(&scene, PAPER) else {
        return;
    };
    let dashed = picture(&scene, DASHED).unwrap();
    // The darkest of the rows where the edge lies.
    let along = |picture: &Picture, x: Range<u32>| -> Vec<u8> {
        x.map(|x| (98..103).map(|y| picture.pixel(x, y)[0]).min().unwrap())
            .collect()
    };
    let white = |row: &[u8]| row.iter().filter(|c| **c > 250).count();
    // The visible end of the edge is a full line, faces and background are white paper.
    for picture in [&removed, &dashed] {
        assert!(along(picture, 65..95).iter().all(|c| *c < 80));
        assert_eq!(picture.pixel(160, 75), [255; 3]);
        assert_eq!(picture.pixel(10, 10), [255; 3]);
        let sides: Vec<u32> = (270..310)
            .filter(|x| picture.pixel(*x, 120)[0] < 128)
            .collect();
        // The post stands from x 120.5 to 140.5, seen in the columns 280 and 300.
        assert!(sides.iter().any(|x| x.abs_diff(280) <= 1), "{sides:?}");
        assert!(sides.iter().any(|x| x.abs_diff(300) <= 1), "{sides:?}");
        assert!(sides.iter().all(|x| !(283..297).contains(x)), "{sides:?}");
    }
    let hidden = along(&removed, 105..215);
    assert_eq!(white(&hidden), hidden.len());
    let hidden = along(&dashed, 105..215);
    let changes = hidden
        .windows(2)
        .filter(|pair| (pair[0] > 250) != (pair[1] > 250))
        .count();
    // A dash and its gap are 16 mm and so 16 pixels long: at least 6 of them on 110 pixels. The two
    // edges must not fill each other's gaps.
    assert!(changes >= 12, "{hidden:?}");
    assert!(white(&hidden) > 20 && white(&hidden) < 80, "{hidden:?}");
}

/// Contrast after WCAG 2: brightness as light, and a little glare on both.
fn contrast(one: [u8; 3], other: [u8; 3]) -> f64 {
    let light = |c: u8| match f64::from(c) / 255.0 {
        c if c <= 0.04045 => c / 12.92,
        c => ((c + 0.055) / 1.055).powf(2.4),
    };
    let bright = |[r, g, b]: [u8; 3]| 0.2126 * light(r) + 0.7152 * light(g) + 0.0722 * light(b);
    let (one, other) = (bright(one) + 0.05, bright(other) + 0.05);
    (one / other).max(other / one)
}

#[test]
fn lines_on_the_ground_of_the_window_have_the_colour_of_the_part_and_can_be_read() {
    // From the front, the left edge of the first box fills the column 160 - 60.5 = 99.5, which is the pixel
    // 99. The upper edge of the second one runs behind it, in one of the rows 98 to 102.
    let scene = |own: [f32; 3], paint: Option<[f32; 3]>| {
        let mut scene = Scene::new();
        let front = box_mesh(v(-60.5, 0.0, -60.0), v(60.0, 10.0, 60.0));
        scene.insert(SceneItem {
            paint,
            ..SceneItem::new(1, Arc::new(front), Frame::WORLD, own)
        });
        let behind = [v(-100.0, 50.0, -20.0), v(100.0, 60.0, 20.5)];
        add_box(&mut scene, 2, behind[0], behind[1], RED);
        scene
    };
    let lines = Way(DisplayMode::HiddenLine, true, false);
    let dashed = Way(DisplayMode::HiddenLine, true, true);
    for theme in [Theme::light(), Theme::dark()] {
        let shot = Shot {
            theme,
            ..Shot::default()
        };
        let camera = from_the_front();
        // How many columns between the sides of the first box show the edge behind it.
        let shows = |picture: &Picture| {
            let differs = |x: u32| (98..103).any(|y| picture.pixel(x, y) != picture.pixel(10, y));
            (105..215).filter(|x| differs(*x)).count()
        };
        // The palest and the darkest part there can be, and one that was painted.
        for (own, paint) in [([1.0; 3], None), ([0.0; 3], None), (RED, Some(GREEN))] {
            let scene = scene(own, paint);
            let Some(wires) = shot.take(&camera, &scene, WIRES) else {
                return;
            };
            let lines = shot.take(&camera, &scene, lines).unwrap();
            for picture in [&wires, &lines] {
                let (edge, ground) = (picture.pixel(99, 75), picture.pixel(10, 75));
                let contrast = contrast(edge, ground);
                assert!(contrast > 4.5, "{own:?}: {edge:?} on {ground:?}");
                let least = edge[0].max(edge[2]);
                let is_green = edge[1].saturating_sub(least) > 40;
                assert_eq!(is_green, paint.is_some(), "{edge:?}");
                // Nothing but the ground, which is not the same from top to bottom.
                for y in [75, 170] {
                    assert_eq!(picture.pixel(160, y), picture.pixel(10, y));
                }
            }
            assert_eq!((shows(&wires), shows(&lines)), (110, 0));
        }
        let some = shows(&shot.take(&camera, &scene(RED, None), dashed).unwrap());
        assert!((30..90).contains(&some), "{some} of 110");
    }
    // Solid bodies: the paint counts where colours are shown, the material keeps its own.
    let scene = scene(RED, Some(GREEN));
    let colour = picture(&scene, Way(DisplayMode::Colour, true, false)).unwrap();
    let [red, green, _] = colour.pixel(160, 120);
    assert!(green.saturating_sub(red) > 40, "{red} {green}");
    let [red, green, _] = picture(&scene, EDGES).unwrap().pixel(160, 120);
    assert!(red.saturating_sub(green) > 40, "{red} {green}");
}

#[test]
fn what_cannot_be_seen_leaves_no_lines() {
    // A sheet of 15 mm and a stud that touches it from behind. The eye is 15 m away and looks at the
    // sheet with 15 degrees between them; there a pixel is 2 * tan(22.5 degrees) * 15000 / 240 = 52 mm.
    // It passes the edge of the sheet and meets the plane behind the stud (120 mm deep) at least
    // 625 - 120 / tan(15 degrees) = 177 mm from the middle; the stud ends at 30.
    let mut sheet = Scene::new();
    add_box(
        &mut sheet,
        1,
        v(-625.0, 0.0, 0.0),
        v(625.0, 15.0, 2500.0),
        RED,
    );
    let mut with_stud = sheet.clone();
    add_box(
        &mut with_stud,
        2,
        v(-30.0, 15.0, 100.0),
        v(30.0, 135.0, 2400.0),
        RED,
    );
    let mut from_far = Camera {
        target: v(0.0, 0.0, 1250.0),
        distance: 15_000.0,
        ..Camera::default()
    };
    from_far.set_view(StandardView::Front);
    from_far.yaw += 75f64.to_radians();
    // A front face that the kernel has divided along a diagonal; its triangles are the numbers 4 and 5.
    let whole = box_mesh(v(-50.0, 0.0, -50.0), v(50.0, 20.0, 50.0));
    let mut divided = whole.clone();
    divided.triangle_faces[5] = 6;
    divided
        .edges
        .push(vec![v(-50.0, 0.0, -50.0), v(50.0, 0.0, 50.0)]);
    let [whole, divided] = [whole, divided].map(|mesh| {
        let mut scene = Scene::new();
        scene.insert(SceneItem::new(1, Arc::new(mesh), Frame::WORLD, RED));
        scene
    });
    let cases = [
        ("stud", from_far, sheet, with_stud),
        ("division", from_the_front(), whole, divided),
    ];
    for (name, camera, without, with) in cases {
        let mode = EDGES;
        // The shadow on the ground knows the stud, too.
        let shot = Shot {
            shading: Shading {
                ground: false,
                ..Shading::default()
            },
            ..Shot::default()
        };
        let Some(plain) = shot.take(&camera, &without, mode) else {
            return;
        };
        let full = shot.take(&camera, &with, mode).unwrap();
        // One step of a colour is rounding.
        let values = plain.0.iter().zip(&full.0);
        let other = values.filter(|(a, b)| a.abs_diff(**b) > 1).count();
        assert_eq!(other, 0, "{name}: values that differ");
    }
}

#[test]
fn a_stud_seen_from_its_edge_does_not_come_through_the_sheet_before_it() {
    // The stud stands behind a sheet of 15 mm that covers it on all sides, so the picture must be the same
    // without it. It lies three times in the same place, and the number that decides which one is seen moves
    // its faces. A pixel is 2 * tan(22.5 degrees) * 6000 / 240 = 21 mm, more than the sheet is thick. In
    // perspective the eye moves over the side of the stud at x = 0, which it then sees from its edge; in a
    // parallel view it always does.
    let mut sheet = Scene::new();
    add_box(
        &mut sheet,
        1,
        v(-900.0, 0.0, 0.0),
        v(900.0, 15.0, 2500.0),
        RED,
    );
    let mut with_stud = sheet.clone();
    for id in 2..=4 {
        let stud = [v(-60.0, 15.0, 200.0), v(0.0, 175.0, 2300.0)];
        add_box(&mut with_stud, id, stud[0], stud[1], GREEN);
    }
    let shot = Shot {
        shading: Shading {
            contact: false,
            ground: false,
            ..Shading::default()
        },
        ..Shot::default()
    };
    for projection in [Projection::Perspective, Projection::Parallel] {
        for step in -20..=20 {
            let mut camera = Camera {
                target: v(f64::from(step) * 3.0, 0.0, 1250.0),
                distance: 6000.0,
                projection,
                ..Camera::default()
            };
            camera.set_view(StandardView::Front);
            let Some(plain) = shot.take(&camera, &sheet, EDGES) else {
                return;
            };
            let full = shot.take(&camera, &with_stud, EDGES).unwrap();
            let values = plain.0.iter().zip(&full.0);
            let other = values.enumerate().filter(|(_, (a, b))| a.abs_diff(**b) > 1);
            let other: Vec<_> = other.take(8).collect();
            assert!(other.is_empty(), "{projection:?}, {step}: {other:?}");
        }
    }
}

#[test]
fn a_section_that_cuts_nothing_shows_no_inside() {
    // With a section the inside of a body has the pale colour of a cut. The rafter leans, so that its lower
    // side is seen nearly from its edge, and nothing of the inside may come out at the rim.
    let slope = DVec3::new(0.8, 0.0, 0.6);
    let frame = Frame::new(v(-900.0, 0.0, 700.0), slope, DVec3::Y).unwrap();
    let mesh = box_mesh(v(0.0, 0.0, 0.0), v(1800.0, 80.0, 200.0));
    let mut scene = Scene::new();
    scene.insert(SceneItem::new(1, Arc::new(mesh), frame, RED));
    let shot = Shot {
        shading: Shading {
            contact: false,
            ground: false,
            ..Shading::default()
        },
        ..Shot::default()
    };
    for projection in [Projection::Perspective, Projection::Parallel] {
        let mut camera = Camera {
            target: v(0.0, 0.0, 1300.0),
            distance: 6000.0,
            projection,
            ..Camera::default()
        };
        camera.set_view(StandardView::Front);
        camera.pitch = -0.02;
        let mut cut = scene.clone();
        // Everything before y = -500 goes, and there is nothing.
        cut.set_section(Section::new(v(0.0, -500.0, 0.0), DVec3::NEG_Y));
        let Some(plain) = shot.take(&camera, &scene, EDGES) else {
            return;
        };
        let full = shot.take(&camera, &cut, EDGES).unwrap();
        let values = plain.0.iter().zip(&full.0).enumerate();
        let other: Vec<_> = values
            .filter(|(_, (a, b))| a.abs_diff(**b) > 1)
            .take(8)
            .collect();
        assert!(other.is_empty(), "{projection:?}: {other:?}");
    }
}

#[test]
fn a_slim_part_keeps_its_colour_between_its_edges() {
    // Seen from the front, 1 pixel is 1 mm. A part of 60 mm has room for full edges: dark lines at both
    // sides. A batten of 4 mm has 4 pixels; two full edges would leave nothing of its colour.
    let brightness = |half: f64, display: Way| -> Option<Vec<f64>> {
        let mut scene = Scene::new();
        add_box(
            &mut scene,
            1,
            v(-half, 0.0, -90.0),
            v(half, 20.0, 120.0),
            RED,
        );
        let shown = picture(&scene, display)?;
        let half = half as u32;
        let row = shown.pixels(160 - half..160 + half, 120..121);
        Some(row.iter().map(|pixel| f64::from(pixel[0])).collect())
    };
    for (half, darkest_from, darkest_to) in [(30.0, 0.0, 0.5), (2.0, 0.6, 0.95)] {
        let Some(edges) = brightness(half, EDGES) else {
            return;
        };
        let plain = brightness(half, FACES).unwrap();
        let shares = edges.iter().zip(plain).map(|(edge, plain)| edge / plain);
        let darkest = shares.fold(1.0, f64::min);
        assert!(
            (darkest_from..darkest_to).contains(&darkest),
            "{} mm wide: {darkest} of its colour left",
            2.0 * half
        );
    }
}

#[test]
fn a_face_that_parts_share_has_one_owner_who_is_seen_and_picked() {
    const HULL: u64 = 1;
    const BOARD: u64 = 2;
    const FOIL: u64 = 3;
    // The front of the hull is the square of 200 x 160 in the plane y = 0. The board fills
    // x -40..30, z -50..60 of the very same plane.
    let hull = [v(-100.0, 0.0, -80.0), v(100.0, 100.0, 80.0)];
    let board = (BOARD, [v(-40.0, 0.0, -50.0), v(30.0, 60.0, 60.0)]);
    // As high as the hull but for half a millimetre: at the top the hull lies before the board, at the
    // front the board before the hull. Both have to hold.
    let post = (BOARD, [v(-40.0, 0.0, -50.0), v(30.0, 60.0, 79.5)]);
    let foil = (FOIL, [v(-90.0, -0.2, -70.0), v(90.0, 0.0, 70.0)]);
    // Wholly inside the hull, so only the section, at y = 10, brings the two into one plane.
    let core = (BOARD, [v(-40.0, 5.0, -50.0), v(30.0, 60.0, 60.0)]);
    let half = Section::new(v(0.0, 10.0, 0.0), -DVec3::Y);
    // (case, parts besides the hull, selected, section, who is seen where the board is)
    let cases = [
        ("the smaller one", vec![board], None, None, BOARD),
        ("the selected one", vec![board], Some(HULL), None, HULL),
        ("a ring", vec![post], None, None, BOARD),
        ("a foil before both", vec![board, foil], None, None, FOIL),
        ("in the section", vec![core], Some(HULL), half, HULL),
    ];
    let front = from_the_front();
    let from = |distance: f64, turn: f64, pitch: f64| Camera {
        projection: Projection::Perspective,
        distance,
        yaw: front.yaw + turn.to_radians(),
        pitch: pitch.to_radians(),
        ..front
    };
    // Square, slanted, nearly along the face, from afar.
    let cameras = [
        front,
        from(500.0, 35.0, 25.0),
        from(500.0, 75.0, 5.0),
        from(2500.0, -30.0, 20.0),
    ];
    let size = DVec2::new(f64::from(SIZE[0]), f64::from(SIZE[1]));
    for (name, others, selected, section, owner) in cases {
        let mut scene = Scene::new();
        // The hull red, the board green, the foil blue.
        let depth = if section.is_some() { 10.0 } else { 0.0 };
        for (id, [min, max]) in std::iter::once((HULL, hull)).chain(others) {
            let color = std::array::from_fn(|i| if i as u64 + 1 == id { 0.9 } else { 0.1 });
            add_box(&mut scene, id, min, max, color);
        }
        scene.set_section(section);
        if let Some(id) = selected {
            scene.set_selected(id, true);
        }
        for (number, camera) in cameras.iter().enumerate() {
            let shown = picture_from(camera, &scene, FACES);
            for (across, up) in (0..100).map(|i| (f64::from(i % 10), f64::from(i / 10))) {
                // On the board, a fifth of its size away from its edges.
                let y = if owner == FOIL { -0.2 } else { depth };
                let place = v(-26.0 + across * 42.0 / 9.0, y, -28.0 + up * 66.0 / 9.0);
                let (px, _) = camera.project(place, size).unwrap();
                let hit = scene.pick(&camera.ray(px, size)).map(|hit| hit.item);
                assert_eq!(hit, Some(owner), "{name}, view {number}: picked at {place}");
                let Some(shown) = &shown else { continue };
                let [r, g, b] = shown.pixel(px.x as u32, px.y as u32);
                // The colour of the selection is orange: the most red as well.
                let seen = if r > g && r > b {
                    HULL
                } else if g > b {
                    BOARD
                } else {
                    FOIL
                };
                assert_eq!(seen, owner, "{name}, view {number}: seen at {place}");
                // Cut faces are pale, with much blue, and that of the selection has none.
                let tinted = section.is_none() || b < 120;
                assert!(tinted, "{name}, view {number}: the board at {place}");
            }
        }
    }
}

#[test]
fn a_timber_that_runs_past_the_eye_looks_like_one_that_ends_before_it() {
    // Cut lengthwise at y = 50. The eye stands 145 mm before the cut and looks along the timber to the
    // left, so the picture ends on the right near x = 170. There is nothing to see of what comes
    // after that: 70 mm more, or 4 m that end far behind the eye. The pattern of the cut face stays too.
    let front = from_the_front();
    let camera = Camera {
        projection: Projection::Perspective,
        target: v(0.0, 50.0, 0.0),
        distance: 300.0,
        yaw: front.yaw + 60f64.to_radians(),
        pitch: 15f64.to_radians(),
        ..front
    };
    let shown = |filling, end| {
        let mut scene = Scene::new();
        let timber = [v(-900.0, 0.0, -60.0), v(end, 100.0, 40.0)];
        add_box(&mut scene, 1, timber[0], timber[1], RED);
        scene.update(1, |item| item.filling = filling);
        scene.set_section(Section::new(v(0.0, 50.0, 0.0), -DVec3::Y));
        let picture = picture_from(&camera, &scene, EDGES).unwrap();
        picture.pixels(0..SIZE[0], 0..SIZE[1])
    };
    for filling in [Filling::Timber, Filling::Other] {
        let (short, long) = (shown(filling, 240.0), shown(filling, 4000.0));
        let off =
            |(a, b): &(&[u8; 3], &[u8; 3])| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 30);
        let off = short.iter().zip(&long).filter(off).count();
        assert!(off < 20, "{filling:?}: {off} pixels differ");
    }
}

#[test]
fn what_is_selected_behind_others_shows_as_an_outline() {
    // The post is 40 wide and 100 high and stands behind the wall. From the front one pixel is one
    // millimetre, so its outline is 2 * (40 + 100) = 280 pixels long and at least a pixel wide.
    let shown = |selected: u64, hovered: Option<u64>| {
        let mut scene = Scene::new();
        let wall = [v(-100.0, 0.0, -80.0), v(100.0, 10.0, 80.0)];
        add_box(&mut scene, 0, wall[0], wall[1], RED);
        for id in 1..=30 {
            let post = [v(-20.0, 20.0, -50.0), v(20.0, 60.0, 50.0)];
            add_box(&mut scene, id, post[0], post[1], GREEN);
            scene.set_selected(id, id <= selected);
        }
        let shot = Shot {
            hovered,
            ..Shot::default()
        };
        let shown = shot.take(&from_the_front(), &scene, FACES)?;
        let wall = shown.pixel(80, 60);
        let changed = |x: Range<u32>, y: Range<u32>| {
            let pixels = shown.pixels(x, y);
            pixels.iter().filter(|pixel| !close(**pixel, wall)).count()
        };
        // On the whole wall, and in the middle of the post.
        Some((changed(65..255, 45..195), changed(145..175, 75..165)))
    };
    let Some((outline, filling)) = shown(1, None) else {
        return;
    };
    assert!((280..900).contains(&outline), "{outline} pixels of outline");
    assert_eq!(filling, 0, "only an outline");
    // Not for what is under the pointer, and not for so many that nobody could tell them apart.
    assert_eq!(shown(0, Some(1)), Some((0, 0)));
    assert_eq!(shown(30, None), Some((0, 0)));
}

/// How bright a colour looks, 0 to 255.
fn brightness([r, g, b]: [u8; 3]) -> f64 {
    (0.2126 * f64::from(r) + 0.7152 * f64::from(g) + 0.0722 * f64::from(b)).round()
}

#[test]
fn the_faces_of_a_house_are_apart_from_every_side() {
    // A cube of 100 around the origin, seen from above over each of its corners. The middles of the two
    // walls that are seen lie left and right of the corner, the middle of the top above it.
    let mut scene = Scene::new();
    let half = DVec3::splat(50.0);
    add_box(&mut scene, 1, -half, half, [0.8, 0.65, 0.45]);
    let size = DVec2::new(f64::from(SIZE[0]), f64::from(SIZE[1]));
    for theme in [Theme::dark(), Theme::light()] {
        let shot = Shot {
            theme,
            ..Shot::default()
        };
        for corner in 0..4 {
            let yaw = f64::from(45 + corner * 90).to_radians();
            let camera = Camera {
                target: DVec3::ZERO,
                distance: 400.0,
                yaw,
                pitch: 30f64.to_radians(),
                ..Camera::default()
            };
            let Some(shown) = shot.take(&camera, &scene, FACES) else {
                return;
            };
            // The walls on both sides of the corner look 45 degrees past the eye.
            let wall = |by: f64| {
                let (sin, cos) = (yaw + by.to_radians()).sin_cos();
                v(cos, sin, 0.0).round() * 50.0
            };
            let [top, left, right] = [DVec3::Z * 50.0, wall(-45.0), wall(45.0)].map(|place| {
                let (px, _) = camera.project(place, size).unwrap();
                brightness(shown.pixel(px.x as u32, px.y as u32))
            });
            assert!(
                top > left + 8.0 && left > right + 20.0 && right > 60.0,
                "corner {corner}: top {top}, left {left}, right {right}"
            );
        }
    }
}

#[test]
fn light_is_missing_in_corners_and_only_there() {
    // From the front one pixel is one millimetre. A batten of 60 x 12 lies on the wall whose face is
    // y = 0; the wall is seen on both sides of it. The batten reaches from x = -30 to 30.
    let shown = |gap: f64, contact: bool| {
        let mut scene = Scene::new();
        let wood = [0.8, 0.65, 0.45];
        add_box(
            &mut scene,
            1,
            v(-160.0, 0.0, -120.0),
            v(160.0, 20.0, 120.0),
            wood,
        );
        add_box(
            &mut scene,
            2,
            v(-30.0, -12.0 - gap, -120.0),
            v(30.0, -gap, 120.0),
            wood,
        );
        let shot = Shot {
            shading: Shading {
                contact,
                ..Shading::default()
            },
            ..Shot::default()
        };
        // The reach follows the picture near by, so it is 24 mm here.
        let picture = shot.take(&from_the_front(), &scene, FACES)?;
        let mean = |x: Range<u32>| {
            let pixels = picture.pixels(x, 60..180);
            pixels.iter().map(|p| brightness(*p)).sum::<f64>() / pixels.len() as f64
        };
        // Beside the batten, and on the open wall.
        Some([mean(193..199), mean(260..300)])
    };
    // (gap between batten and wall, shade switched on, whether the wall is darker beside the batten)
    let cases = [(0.0, true, true), (0.0, false, false), (400.0, true, false)];
    let mut open = Vec::new();
    for (gap, contact, darker) in cases {
        let Some([beside, far]) = shown(gap, contact) else {
            return;
        };
        assert_eq!(
            beside < far - 4.0,
            darker,
            "gap {gap}, shade {contact}: {beside} beside the batten, {far} on the open wall"
        );
        assert!(darker || (beside - far).abs() < 2.0, "{beside} and {far}");
        open.push(far);
    }
    assert!(
        open.iter().all(|far| (far - open[0]).abs() < 2.0),
        "{open:?}"
    );
}

/// How much neighbours in a part of the picture differ from left to right and from top to bottom, and how
/// bright the part is, all as means.
fn texture(picture: &Picture, x: Range<u32>, y: Range<u32>) -> [f64; 3] {
    let at = |x, y| brightness(picture.pixel(x, y));
    let mut sums = [0.0; 3];
    for (x, y) in y.clone().flat_map(|y| x.clone().map(move |x| (x, y))) {
        sums[0] += (at(x + 1, y) - at(x, y)).abs();
        sums[1] += (at(x, y + 1) - at(x, y)).abs();
        sums[2] += at(x, y);
    }
    sums.map(|sum| sum / f64::from(x.len() as u32 * y.len() as u32))
}

#[test]
fn a_timber_shows_grain_along_it_and_rings_at_its_end() {
    let shown = |material, view, grain, pixel: f64, display| {
        let mut scene = Scene::new();
        let mesh = Arc::new(box_mesh(
            v(-1600.0, -100.0, -100.0),
            v(1600.0, 100.0, 100.0),
        ));
        scene.insert(SceneItem {
            material,
            ..SceneItem::new(1, mesh, Frame::WORLD, [0.8, 0.65, 0.45])
        });
        let mut camera = from_the_front();
        camera.set_view(view);
        camera.distance *= pixel;
        let shading = Shading {
            contact: false,
            ground: false,
            grain,
            ..Shading::default()
        };
        let shot = Shot {
            shading,
            ..Shot::default()
        };
        shot.take(&camera, &scene, display)
    };
    let (side, end) = (StandardView::Front, StandardView::Right);
    let plain = FACES;
    // One pixel is a millimetre: 160 mm along the timber and nearly all of its 200 mm across.
    let near = |material, view, grain| {
        let picture = shown(material, view, grain, 1.0, plain)?;
        Some(texture(&picture, 80..240, 40..200))
    };
    let Some(without) = near(Material::Timber, side, 0) else {
        return;
    };
    assert_eq!(without[..2], [0.0, 0.0], "one colour");
    let [along, across, bright] = near(Material::Timber, side, 50).unwrap();
    assert!(across > 0.3 && across > 3.0 * along, "{along} {across}");
    // Seen as a whole it keeps its colour, but for the little by which timbers differ.
    assert!((bright / without[2] - 1.0).abs() < 0.016, "{bright}");
    // Rings run in all directions.
    let [level, upright, _] = near(Material::Timber, end, 50).unwrap();
    assert!(level > 0.3 && upright > 0.3, "{level} {upright}");
    // At 20 mm for a pixel the timber is ten pixels high and 160 long. Even at full strength nothing is left
    // that could swim, only a soft light and dark.
    let far = shown(Material::Timber, side, 100, 20.0, plain).unwrap();
    let [along, across, _] = texture(&far, 100..220, 117..122);
    assert!(along < 1.2 && across < 1.2, "{along} {across}");
    // On paper and without faces there is nothing to see it on.
    for display in [PAPER, WIRES] {
        let [with, without] =
            [100, 0].map(|grain| shown(Material::Timber, side, grain, 0.5, display));
        assert!(with.unwrap().0 == without.unwrap().0, "{display:?}");
    }
}

/// A wall of 3 x 0.24 x 2.4 m from the front, and the same lying on its back, turned and cut slantwise. The mean of
/// what is seen is the colour of the wall within 3 percent, near and far, and the pattern is there.
#[test]
fn every_pattern_keeps_the_colour_of_the_material() {
    let whole = |material, grain, pixel: f64| {
        let mut scene = Scene::new();
        let mesh = Arc::new(box_mesh(
            v(-1500.0, -120.0, -1200.0),
            v(1500.0, 120.0, 1200.0),
        ));
        scene.insert(SceneItem {
            material,
            ..SceneItem::new(3, mesh, Frame::WORLD, [0.7, 0.68, 0.64])
        });
        let mut camera = from_the_front();
        camera.distance *= pixel;
        let shot = Shot {
            shading: Shading {
                contact: false,
                ground: false,
                grain,
                ..Shading::default()
            },
            ..Shot::default()
        };
        let picture = shot.take(&camera, &scene, FACES).unwrap();
        texture(&picture, 10..309, 10..229)
    };
    // The picture is brighter where the light is linear; squares of what is stored come close to it.
    for material in Material::ALL.into_iter().filter(|own| own.lies_in_body()) {
        for pixel in [0.8, 4.0, 9.0] {
            let without = whole(material, 0, pixel)[2];
            let [level, upright, with] = whole(material, 100, pixel);
            assert!(
                (with / without - 1.0).abs() < 0.03,
                "{material:?} at {pixel}: {with} {without}"
            );
            assert!(
                pixel > 1.0 || level + upright > 0.2,
                "{material:?}: {level} {upright}"
            );
        }
    }
}

/// Seen from the front, courses of 83.3 mm lie one above the other: whatever axis of the part stands upright, the
/// picture changes more from top to bottom than from left to right.
#[test]
fn courses_lie_level_in_a_wall_that_stands() {
    let (long, thin, high) = (900.0, 60.0, 700.0);
    let level = |frame: Frame, size: DVec3| {
        let mut scene = Scene::new();
        scene.insert(SceneItem {
            material: Material::Brick,
            ..SceneItem::new(1, Arc::new(box_mesh(-size, size)), frame, [0.6; 3])
        });
        let mut camera = from_the_front();
        camera.distance *= 5.0;
        let shot = Shot {
            shading: Shading {
                contact: false,
                ground: false,
                grain: 100,
                ..Shading::default()
            },
            ..Shot::default()
        };
        let picture = shot.take(&camera, &scene, FACES).unwrap();
        let [along, across, _] = texture(&picture, 20..300, 20..220);
        (along, across)
    };
    let frame = |x, y| Frame::new(DVec3::ZERO, x, y).unwrap();
    for (name, frame, size) in [
        (
            "a layer of a wall",
            frame(DVec3::X, DVec3::Z),
            v(long, high, thin),
        ),
        ("drawn like a beam", Frame::WORLD, v(long, thin, high)),
        (
            "drawn like a post",
            frame(DVec3::Z, DVec3::X),
            v(high, long, thin),
        ),
    ] {
        let (along, across) = level(frame, size);
        assert!(
            across > 1.3 * along && along > 0.1,
            "{name}: {along} {across}"
        );
    }
}

#[test]
fn a_model_throws_a_shadow_on_the_ground_under_it() {
    let mut scene = Scene::new();
    // A block of 2 m that ends at x = 1000.
    let block = [v(-1000.0, -1000.0, 0.0), v(1000.0, 1000.0, 1000.0)];
    add_box(&mut scene, 1, block[0], block[1], RED);
    let above = Camera {
        target: v(1250.0, 0.0, 0.0),
        distance: 6000.0,
        yaw: 0.0,
        pitch: 40f64.to_radians(),
        ..Camera::default()
    };
    let below = Camera {
        pitch: -above.pitch,
        ..above
    };
    let all = Shading::default();
    let none = Shading {
        ground: false,
        ..all
    };
    let mut middle = |camera: &Camera, display, shading, ghost: bool| {
        scene.set_ghost(1, ghost);
        let shot = Shot {
            theme: Theme::light(),
            shading,
            ..Shot::default()
        };
        // The camera looks at the ground beside the block. A little above that, it still sees the ground
        // from above, and from below through the ground the side of the block.
        let shown = shot.take(camera, &scene, display)?;
        Some(brightness(shown.pixel(160, 116)))
    };
    let shaded = FACES;
    let Some(plain) = middle(&above, shaded, none, false) else {
        return;
    };
    let dark = middle(&above, shaded, all, false).unwrap();
    assert!((40.0..120.0).contains(&(plain - dark)), "{plain}, {dark}");
    // A ghost throws none, from below the ground is not there, and paper stays white.
    assert_eq!(middle(&above, shaded, all, true), Some(plain));
    let from_below = [none, all].map(|shading| middle(&below, shaded, shading, false));
    assert_eq!(from_below[0], from_below[1]);
    let paper = middle(&above, PAPER, all, false);
    assert_eq!(paper, Some(255.0));
}

#[test]
fn aids_go_behind_solids_and_small_parts_can_be_switched_off() {
    let mut scene = Scene::new();
    add_box(
        &mut scene,
        1,
        v(-60.0, 0.0, -60.0),
        v(60.0, 10.0, 60.0),
        RED,
    );
    let blue = [20, 60, 250];
    for (id, y, z) in [(1, 50.0, 20.5), (2, -50.0, -19.5)] {
        let shape = AidShape::Endless {
            point: v(700.0, y, z),
            direction: DVec3::X,
        };
        scene.insert_aid(Aid {
            style: LineStyle::Solid,
            color: AidColor::Own(blue),
            ..Aid::new(id, shape)
        });
    }
    let washer = Arc::new(cylinder_mesh(12.0, 5.0, 24));
    for (id, x) in [(1, -30.0), (2, 30.0)] {
        let frame = Frame::new(v(x, 0.0, 40.0), DVec3::X, DVec3::Z).unwrap();
        scene.insert_part(Part::new(id, 1, Arc::clone(&washer), frame, GREEN));
    }
    let Some(shown) = picture(&scene, FACES) else {
        return;
    };
    let is_blue = |x: u32, z: i32| {
        let y = (120 - z) as u32;
        let column: Vec<_> = (y - 1..y + 2).map(|y| shown.pixel(x, y)).collect();
        column.iter().any(|pixel| pixel[2] > 150 && pixel[0] < 90)
    };
    // The line behind the box is seen beside it, the one before it everywhere.
    assert_eq!([is_blue(20, 20), is_blue(160, 20)], [true, false]);
    assert_eq!([is_blue(20, -20), is_blue(160, -20)], [true, true]);
    let green = |picture: &Picture, x| {
        let [r, g, _] = picture.pixel(x, 80);
        g > r + 40
    };
    assert_eq!(
        [130, 160, 190].map(|x| green(&shown, x)),
        [true, false, true]
    );
    // As wires they are lines of their own colour, through which one sees the ground.
    let wires = picture(&scene, WIRES).unwrap();
    let lines = wires.pixels(115..146, 65..96);
    let greens = lines.iter().filter(|[r, g, _]| *g > r.saturating_add(40));
    assert!((30..400).contains(&greens.count()));
    scene.show_parts(false);
    let without = picture(&scene, FACES).unwrap();
    assert!(![130, 160, 190].iter().any(|x| green(&without, *x)));
}

#[test]
fn lettering_is_part_of_the_picture() {
    let mut scene = Scene::new();
    add_box(
        &mut scene,
        1,
        v(-60.0, 0.0, -60.0),
        v(60.0, 10.0, 60.0),
        RED,
    );
    // The marked place lies in the solid; the badge of 20 x 20 stands 24 pixels above it.
    scene.set_markers(vec![Marker {
        id: 1,
        at: v(0.0, 5.0, 0.0),
        text: "8".into(),
        kind: Highlight::Finding,
    }]);
    let Some(picture) = picture(&scene, FACES) else {
        return;
    };
    let badge = picture.pixels(153..168, 89..104);
    let plain = count(&badge, Theme::dark().finding);
    let bright = |pixel: &&[u8; 3]| pixel.iter().all(|channel| *channel > 200);
    let number = badge.iter().filter(bright).count();
    assert!(
        plain > 80,
        "{plain} of 225 pixels in the colour of a finding"
    );
    assert!((10..90).contains(&number), "{number} pixels of the number");
}

/// The label stands on the face towards the eye: the solid itself does not hide it, one before it does. The text is
/// wider than the 8 pixels of the small solid. A label can also be there only while its solid is selected.
#[test]
fn a_label_stands_at_its_solid_until_that_is_too_small_or_hidden() {
    let cases = [
        (60.0, false, None, true),
        (60.0, true, None, false),
        (4.0, false, None, false),
        (60.0, false, Some(false), false),
        (60.0, false, Some(true), true),
    ];
    for (half, is_behind, selected, seen) in cases {
        let mut scene = Scene::new();
        let corner = v(half, 5.0, half);
        add_box(&mut scene, 1, -corner, corner, RED);
        if is_behind {
            add_box(
                &mut scene,
                2,
                v(-60.0, -30.0, -60.0),
                v(60.0, -20.0, 60.0),
                RED,
            );
        }
        scene.set_captions(vec![Caption {
            at: DVec3::ZERO,
            reach: [DVec3::X * half, DVec3::Y * 5.0, DVec3::Z * half],
            text: "HIMMEL".into(),
            only_with: selected.map(|_| 1),
        }]);
        scene.set_selected(1, selected == Some(true));
        let Some(shown) = picture(&scene, FACES) else {
            return;
        };
        let ink = count(&shown.pixels(120..200, 100..140), Theme::dark().dimension);
        assert_eq!(
            ink > 20,
            seen,
            "{half} {is_behind} {selected:?}: {ink} pixels"
        );
        assert!(seen || ink == 0, "{ink} pixels of a label that is left out");
    }
}

#[test]
fn texts_of_a_plan_keep_their_height_and_hide_behind_solids() {
    // One pixel is one millimetre. The text "HIM" lies in the plane y = `y` of the picture, runs
    // along X, stands on Z and is centred on the origin; the box (y 0 to 10) covers it, as the eye
    // looks from -Y to +Y. A cap height of 40 mm gives letters of about 40 pixels: a few hundred
    // pixels of ink. 4 mm is under the limit of 5 pixels, so nothing is drawn. A text behind the box
    // is hidden, one in front of it is seen.
    let yellow = [255, 255, 0];
    let cases = [
        (40.0, 30.0, false, true),
        (4.0, 30.0, false, false),
        (40.0, 50.0, true, false),
        (40.0, -50.0, true, true),
    ];
    for (height, y, with_box, seen) in cases {
        let mut scene = Scene::new();
        if with_box {
            add_box(
                &mut scene,
                1,
                v(-150.0, 0.0, -80.0),
                v(150.0, 10.0, 80.0),
                RED,
            );
        }
        let text = PlaneText {
            at: v(0.0, y, 0.0),
            direction: DVec3::X,
            up: DVec3::Z,
            height,
            align: [0.5, 0.5],
            text: "HIM".into(),
        };
        scene.insert_aid(Aid {
            color: AidColor::Own(yellow),
            ..Aid::new(1, AidShape::Texts(Arc::new(vec![text])))
        });
        let Some(shown) = picture(&scene, FACES) else {
            return;
        };
        let ink = shown
            .0
            .chunks(4)
            .filter(|p| p[0] > 200 && p[1] > 200 && p[2] < 100)
            .count();
        assert_eq!(
            ink > 150,
            seen,
            "height {height}, y {y}, box {with_box}: {ink} pixels"
        );
        assert!(seen || ink == 0, "{ink} pixels of a text that is left out");
    }
}

/// Rows of ten boxes with sides of 20 mm, one every 30 mm.
fn boxes(count: u32, mesh: impl Fn() -> Arc<Mesh>) -> Scene {
    let mut scene = Scene::new();
    for i in 0..count {
        let place = v(
            f64::from(i % 10) * 30.0 - 140.0,
            0.0,
            f64::from(i / 10) * 30.0 - 40.0,
        );
        let frame = Frame::new(place, DVec3::X, DVec3::Y).unwrap();
        scene.insert(SceneItem::new(
            u64::from(i) + 1,
            mesh(),
            frame,
            [0.2, 0.6, 0.9],
        ));
    }
    scene
}

#[test]
fn equal_elements_share_a_call_and_meshes_that_went_leave_no_trace() {
    let gpu = GpuContext::headless().unwrap();
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue);
    let mut take = |scene: &Scene| {
        let view = RenderView {
            camera: &from_the_front(),
            size: SIZE,
            display: DisplayMode::Material,
            theme: &Theme::dark(),
            hovered: None,
            grid: false,
            work_plane: None,
            pixels_per_point: 1.0,
        };
        renderer.render(scene, &view);
        (Picture(renderer.read_rgba().unwrap().0), renderer.calls())
    };
    let own = || Arc::new(box_mesh(DVec3::ZERO, DVec3::splat(20.0)));
    let one = own();
    let (_, single) = take(&boxes(1, || Arc::clone(&one)));
    let (shared, calls) = take(&boxes(50, || Arc::clone(&one)));
    assert_eq!(calls, single);
    // The box at (x, z) covers the 20 pixels to the right of there and above. The ground is darker.
    for i in 0..50 {
        let (x, z) = (i % 10 * 30 - 130, i / 10 * 30 - 30);
        let pixel = shared.pixel((160 + x) as u32, (120 - z) as u32);
        assert!(pixel[2] > 100, "box {i}: {pixel:?}");
    }
    let mut scene = boxes(50, own);
    assert!(take(&scene).0.0 == shared.0, "with a mesh for each");

    // Whoever works for long leaves many meshes behind. Their room is given back when much of it lies idle,
    // and then all others get new places. 4,000 boxes have 12 edges of 512 bytes each: 25 MB, more than may.
    let mut heavy = Mesh::default();
    for _ in 0..4_000 {
        let first = u32::try_from(heavy.positions.len()).unwrap();
        let face = first / 4;
        heavy.positions.extend(&one.positions);
        heavy.normals.extend(&one.normals);
        let triangles = one.triangles.iter();
        heavy
            .triangles
            .extend(triangles.map(|t| t.map(|corner| corner + first)));
        heavy
            .triangle_faces
            .extend(one.triangle_faces.iter().map(|own| own + face));
        heavy.edges.extend(one.edges.iter().cloned());
    }
    scene.update(1, |item| item.mesh = Arc::new(heavy));
    take(&scene);
    scene.update(1, |item| item.mesh = own());
    assert!(take(&scene).0.0 == shared.0, "after a heavy one");
}

/// Run with `cargo test -p frato-viewport --release --test render -- --ignored --nocapture`.
#[test]
#[ignore = "timing, run by hand"]
fn a_full_scene_render_time() {
    let gpu = GpuContext::headless().unwrap();
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue);
    let theme = Theme::dark();
    let size = [1920, 1080];
    let points = DVec2::new(1920.0, 1080.0);
    let mut scene = Scene::new();
    for i in 0..2000_u32 {
        // A mesh for each, as with timbers that are worked differently.
        let mesh = Arc::new(box_mesh(DVec3::ZERO, v(3000.0, 120.0, 200.0)));
        let origin = v(f64::from(i % 50) * 3200.0, f64::from(i / 50) * 400.0, 0.0);
        let frame = Frame::new(origin, DVec3::X, DVec3::Y).unwrap();
        scene.insert(SceneItem::new(
            u64::from(i) + 1,
            mesh,
            frame,
            [0.8, 0.6, 0.4],
        ));
    }
    let mut camera = Camera::default();
    camera.fit(&scene.corners(), points);
    let mut near = camera;
    near.zoom_about(v(80_000.0, 8000.0, 0.0), 0.08);
    let mut measure = |scene: &Scene, name: &str, shading: Shading| {
        renderer.set_shading(shading);
        for (camera, place) in [(&camera, "whole"), (&near, "near")] {
            let view = RenderView {
                camera,
                size,
                display: DisplayMode::Material,
                theme: &theme,
                hovered: None,
                grid: true,
                work_plane: None,
                pixels_per_point: 1.0,
            };
            // The first picture brings everything to the graphics card.
            let start = Instant::now();
            renderer.render(scene, &view);
            let _ = renderer.read_rgba();
            let first = start.elapsed();
            let rounds = 60;
            let start = Instant::now();
            for _ in 0..rounds {
                renderer.render(scene, &view);
            }
            let submit = start.elapsed() / rounds;
            let _ = renderer.read_rgba();
            let total = start.elapsed() / rounds;
            println!("{name}, {place}: {total:?} a frame, of it {submit:?} CPU; first {first:?}");
        }
        let start = Instant::now();
        for i in 0..100_u32 {
            let cursor = DVec2::new(400.0 + f64::from(i) * 10.0, 300.0 + f64::from(i) * 4.0);
            let query = TargetQuery {
                cursor,
                size: points,
                radius_px: 6.0,
                respect_occlusion: true,
            };
            let _: Option<Target> = scene.target(&camera, &query).map(|hit| hit.target);
            let _ = snap(scene, &camera, &SnapQuery::new(cursor, points, 12.0));
        }
        println!(
            "{name}: {:?} per place of the pointer",
            start.elapsed() / 100
        );
    };
    println!("{}", gpu.adapter_name);
    let all = Shading::default();
    let none = Shading::none();
    measure(&scene, "2,000 timbers", all);
    measure(&scene, "2,000 timbers without shade", none);
    // The first look after a change finds out anew which faces lie in each other.
    let ray = camera.ray(points * 0.5, points);
    scene.pick(&ray);
    let start = Instant::now();
    scene.pick(&ray);
    let plain = start.elapsed();
    scene.update(1, |item| {
        item.frame = item.frame.moved(v(0.0, 1.0, 0.0)).unwrap()
    });
    let start = Instant::now();
    scene.pick(&ray);
    println!("shared faces after a change: {:?}", start.elapsed() - plain);

    let plan = (0..50_000_u32).map(|i| {
        let start = v(f64::from(i % 250) * 640.0, f64::from(i / 250) * 80.0, 0.0);
        vec![start, start + v(500.0, f64::from(i % 7) * 10.0, 0.0)]
    });
    scene.insert_aid(Aid::new(1, AidShape::Plan(Arc::new(plan.collect()))));
    let bolt = Arc::new(cylinder_mesh(8.0, 260.0, 24));
    for i in 0..5000_u32 {
        let place = v(
            f64::from(i % 100) * 1600.0 + 90.0,
            f64::from(i / 100) * 320.0 + 60.0,
            -30.0,
        );
        let frame = Frame::new(place, DVec3::X, DVec3::Y).unwrap();
        scene.insert_part(Part::new(
            u64::from(i),
            1,
            Arc::clone(&bolt),
            frame,
            [0.6; 3],
        ));
    }
    measure(&scene, "with 50,000 lines and 5,000 bolts", all);

    // Every timber is cut and the cut moves in every frame.
    let mut section = Section::new(v(0.0, 0.0, 100.0), DVec3::Z).unwrap();
    scene.set_section(Some(section));
    measure(&scene, "the same cut", all);
    let view = RenderView {
        camera: &camera,
        size,
        display: DisplayMode::Material,
        theme: &theme,
        hovered: None,
        grid: true,
        work_plane: None,
        pixels_per_point: 1.0,
    };
    let rounds = 60;
    let start = Instant::now();
    for _ in 0..rounds {
        section = section.moved(0.5);
        scene.set_section(Some(section));
        renderer.render(&scene, &view);
    }
    let _ = renderer.read_rgba();
    println!("cut moving: {:?} a frame", start.elapsed() / rounds);
}
