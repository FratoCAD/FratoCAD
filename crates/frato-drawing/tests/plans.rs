//! All values are derived by hand from the sizes that stand in `solid/building.rs`: a length on the
//! paper is the length in the building divided by the scale.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)] // test helpers

mod solid;

use std::collections::BTreeMap;
use std::sync::Arc;

use Orientation::{Auto, Landscape, Upright};
use frato_drawing::{
    Blank, Dimensions, Direction, DrawingError, Drawn, DrawnKind, Feature, GridLine, HeightMark,
    InnerChain, Language, LineKind, MAX_GRID, MAX_VIEWS, Marks, Note, Orientation, Paper,
    PartState, Pitch, PlanInput, PlanPart, PlanSpot, PlanView, Section, SeenPlan, Sheet, SheetHead,
    SheetSettings, SpotKind, Text, WallFace, joined_state, part_sheet, plan_lists, plan_sheet,
    shared_sheet, to_dxf, to_pdf, to_svg,
};
use frato_geom::{DVec2, DVec3, Frame, Plane, Region};
use frato_materials::Filling;
use solid::building::{beam, floor, roof, sheet, timber, truss, wall};
use solid::{Hole, prism, rectangle};

const NEAR: f64 = 1e-6;

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn input(parts: Vec<PlanPart>, views: Vec<PlanView>) -> PlanInput {
    PlanInput {
        number: "P1".into(),
        name: "Plan".into(),
        parts,
        views,
        ..PlanInput::default()
    }
}

fn settings(paper: Paper) -> SheetSettings {
    SheetSettings {
        paper,
        language: Language::English,
        ..SheetSettings::default()
    }
}

fn plan(input: &PlanInput, paper: Paper) -> Sheet {
    plan_sheet(input, &settings(paper)).unwrap()
}

/// One view on its own sheet.
fn single(parts: Vec<PlanPart>, view: PlanView, paper: Paper) -> Sheet {
    plan(&input(parts, vec![view]), paper)
}

fn section(direction: Direction, at: DVec3, depth: Option<f64>) -> PlanView {
    PlanView::section(direction, at, depth).unwrap()
}

/// The upper edge of the strip with the part list and the title block.
fn strip(sheet: &Sheet) -> f64 {
    of_kind(sheet, LineKind::Frame)[1][0].y
}

/// What stands above the strip, sorted: names, letters and part numbers, or everything else.
fn texts(sheet: &Sheet, bold: bool) -> Vec<&str> {
    let floor = strip(sheet);
    let own = sheet
        .texts
        .iter()
        .filter(|t| t.bold == bold && t.at.y > floor);
    sorted(own.map(|t| t.content.as_str()).collect())
}

fn sorted(mut list: Vec<&str>) -> Vec<&str> {
    list.sort_unstable();
    list
}

fn of_kind(sheet: &Sheet, kind: LineKind) -> Vec<&[DVec2]> {
    let lines = sheet.lines.iter().filter(|line| line.kind == kind);
    lines.map(|line| line.points.as_slice()).collect()
}

fn around(points: impl IntoIterator<Item = DVec2>) -> (DVec2, DVec2) {
    let start = (DVec2::MAX, DVec2::MIN);
    let points = points.into_iter();
    points.fold(start, |(low, high), p| (low.min(p), high.max(p)))
}

/// The box around everything drawn, on a sheet with one view.
fn picture(sheet: &Sheet) -> (DVec2, DVec2) {
    let mut lines = of_kind(sheet, LineKind::Edge);
    lines.extend(of_kind(sheet, LineKind::Cut));
    around(lines.into_iter().flatten().copied())
}

/// The length of all lines of a kind, in millimetres of the building.
fn length(sheet: &Sheet, kind: LineKind) -> f64 {
    let lines = of_kind(sheet, kind);
    let pieces = lines.iter().flat_map(|line| line.windows(2));
    pieces.map(|p| p[0].distance(p[1])).sum::<f64>() * sheet.scale
}

/// The ticks below the picture and left of it, in millimetres of the building from its lower left
/// corner. The overall height stands farther out and is left out.
fn ticks(sheet: &Sheet) -> [Vec<f64>; 2] {
    let (low, high) = picture(sheet);
    let quads = sheet.fills.iter().filter(|fill| fill.points.len() == 4);
    let middles: Vec<DVec2> = quads
        .map(|q| q.points.iter().sum::<DVec2>() / 4.0)
        .collect();
    let (outmost, _) = around(middles.iter().copied());
    let below = middles.iter().filter(|p| p.y < low.y && p.x < high.x + 1.0);
    let beside = middles
        .iter()
        .filter(|p| p.x < low.x - 0.1 && p.x > outmost.x + 1.0);
    let in_order = |places: Vec<f64>| {
        let places = places.into_iter();
        let mut places: Vec<f64> = places
            .map(|at| (at * sheet.scale * 10.0).round() / 10.0)
            .collect();
        places.sort_by(f64::total_cmp);
        places.dedup();
        places
    };
    [
        in_order(below.map(|p| p.x - low.x).collect()),
        in_order(beside.map(|p| p.y - low.y).collect()),
    ]
}

#[test]
fn a_truss_carries_its_measures() {
    let sheet = single(truss(), PlanView::new(Direction::Front), Paper::A3);
    // 8000 are 320 mm at 1:25; at 1:20 they would be 400 and wider than the 398 inside the frame.
    assert_eq!((sheet.scale, sheet.omitted), (25.0, 0));
    let (low, high) = picture(&sheet);
    assert!((high - low - DVec2::new(320.0, 120.0)).length() < NEAR);
    // Overall 8000 and 3000. The post stands on 4000, the tie beam is 200 high, the chains run to
    // the ends. The rafters rise by 35 degrees and the struts by 45.
    let expected = [
        "1:25", "8000", "3000", "0", "4000", "8000", "0", "200", "3000", "35°", "45°",
    ];
    assert_eq!(texts(&sheet, false), sorted(expected.to_vec()));
    // A chain begins with a circle instead of a tick.
    assert_eq!(ticks(&sheet), [vec![4000.0, 8000.0], vec![200.0, 3000.0]]);
    let numbers = ["Front view", "1", "2", "3", "3", "4", "4"];
    assert_eq!(texts(&sheet, true), sorted(numbers.to_vec()));
    let whole = "8000 × 160 × 3000";
    assert!(sheet.texts.iter().any(|t| t.content == whole));
}

#[test]
fn a_wall_shows_its_studs_and_its_window() {
    // Cut between the sheets and the studs. The window lies between the studs at 1250 to 1310 and
    // at 2440 to 2500, and between the sill at 840 to 900 and the lintel at 2100 to 2340.
    let heights = [60.0, 840.0, 900.0, 2100.0, 2340.0, 2580.0, 2640.0, 2700.0];
    let faces = [
        60.0, 595.0, 655.0, 1250.0, 1310.0, 1845.0, 1905.0, 2440.0, 2500.0, 3095.0, 3155.0, 3720.0,
        3780.0, 4345.0, 4405.0, 4940.0, 5000.0,
    ];
    let axes = [
        30.0, 625.0, 1280.0, 1875.0, 2470.0, 3125.0, 3750.0, 4375.0, 4970.0,
    ];
    let on_axes = "in mm, widths to the axes, heights to the faces";
    for (dimensions, along, up, zeros, note) in [
        (
            Dimensions::Faces,
            &faces[..],
            &heights[..],
            2,
            "in mm, to the faces",
        ),
        // The first axis stands so close to the end that the 0 has no use.
        (Dimensions::Axes, &axes[..], &heights[..], 1, on_axes),
        (Dimensions::Overall, &[], &[], 0, "in mm"),
    ] {
        let view = PlanView {
            dimensions,
            ..section(Direction::Front, v(0.0, 15.0, 0.0), None)
        };
        let sheet = single(wall(), view, Paper::A2);
        // 500 mm wide at 1:10.
        assert_eq!((sheet.scale, sheet.omitted), (10.0, 0));
        let chains = along.iter().chain(up).map(f64::to_string);
        let mut expected: Vec<String> = chains.collect();
        expected.extend(["1:10", "5000", "2700"].map(String::from));
        expected.extend(vec!["0".to_owned(); zeros]);
        expected.sort_unstable();
        assert_eq!(texts(&sheet, false), expected, "{dimensions:?}");
        assert_eq!(ticks(&sheet), [along, up], "{dimensions:?}");
        assert!(sheet.texts.iter().any(|t| t.content == note), "{note}");
    }
}

#[test]
fn a_round_post_is_as_wide_as_its_blank() {
    // A mesh with 12 flat sides, turned by 15 degrees: it is only 200 cos 15 = 193.2 wide.
    let corners: Vec<DVec2> = (0..12)
        .map(|i| DVec2::from_angle(f64::from(i).to_radians() * 30.0) * 100.0 + 100.0)
        .collect();
    let mesh = prism(
        &corners,
        &[],
        |p| DVec3::new(0.0, p.x, p.y),
        DVec3::X * 2500.0,
    );
    let turned = DVec2::from_angle(15_f64.to_radians());
    let post = PlanPart {
        frame: Frame::new(DVec3::ZERO, DVec3::Z, turned.extend(0.0)).unwrap(),
        blank: Blank::Round {
            length: 2500.0,
            diameter: 200.0,
        },
        mesh: Arc::new(mesh),
        features: Vec::new(),
        ..truss().remove(1)
    };
    let sheet = single(vec![post], PlanView::new(Direction::Front), Paper::A4);
    // Only the axis in the middle and the overall size.
    let found = texts(&sheet, false);
    for text in ["100", "200", "2500"] {
        assert!(found.contains(&text), "{text} is not in {found:?}");
    }
}

/// A post 1000 high, in front a board 500 wide and 100 high across its middle, and behind it a block
/// of 60 x 100 that the post hides from the front.
fn board_and_post() -> Vec<PlanPart> {
    vec![
        beam(
            ("1", "Brett"),
            v(0.0, 0.0, 450.0),
            v(500.0, 30.0, 550.0),
            DVec3::X,
        ),
        beam(
            ("2", "Pfosten"),
            v(100.0, 50.0, 0.0),
            v(200.0, 150.0, 1000.0),
            DVec3::Z,
        ),
        beam(
            ("3", "Klotz"),
            v(120.0, 200.0, 500.0),
            v(180.0, 260.0, 600.0),
            DVec3::X,
        ),
    ]
}

#[test]
fn what_lies_behind_is_not_drawn() {
    // From the front: the outline of the board, and of the post what stands above and below it.
    let front = 2.0 * 600.0 + 4.0 * 450.0 + 2.0 * 100.0;
    // From behind: the whole post, the block, and the board without the 100 behind the post.
    let back = 2.0 * 1100.0 + 2.0 * 160.0 + 4.0 * 200.0 + 2.0 * 100.0;
    // On request dashed: in front the post behind the board, and the block up to 600; behind the
    // long edges of the board from side to side of the post. From behind left and right change.
    let of_front = (DVec2::new(100.0, 450.0), DVec2::new(200.0, 600.0));
    let of_back = (DVec2::new(300.0, 450.0), DVec2::new(400.0, 550.0));
    // The size, the axis of the post between the ends, and the heights of what is seen.
    let of_all = ["1:10", "500", "1000", "0", "500", "0", "450", "550", "1000"];
    for (direction, visible, numbers, more, behind) in [
        (
            Direction::Front,
            front,
            vec!["1", "2"],
            vec!["150"],
            of_front,
        ),
        (
            Direction::Back,
            back,
            vec!["1", "2", "3"],
            vec!["350", "500", "600"],
            of_back,
        ),
    ] {
        let measures = [&of_all[..], &more].concat();
        for hidden in [false, true] {
            let view = PlanView {
                name: "V".into(),
                hidden,
                ..PlanView::new(direction)
            };
            let sheet = single(board_and_post(), view, Paper::A4);
            let drawn = length(&sheet, LineKind::Edge);
            assert!((drawn - visible).abs() < 1e-3, "{direction:?}: {drawn}");
            let labels = texts(&sheet, true);
            assert_eq!(labels[..labels.len() - 1], numbers, "{direction:?}");
            assert_eq!(texts(&sheet, false), sorted(measures.clone()));
            let (low, _) = picture(&sheet);
            let dashed = of_kind(&sheet, LineKind::Hidden);
            assert_eq!(dashed.is_empty(), !hidden);
            if hidden {
                let (from, to) = around(dashed.into_iter().flatten().copied());
                let off = ((from - low) * sheet.scale - behind.0)
                    .abs()
                    .max(((to - low) * sheet.scale - behind.1).abs());
                // Dashed lines keep 0.6 mm off at their ends.
                let most = 0.6 * sheet.scale + NEAR;
                assert!(off.max_element() <= most, "{direction:?}: {from} {to}");
            }
            // The board covers the middle of the post, so its number stands above or below.
            if direction == Direction::Front {
                let floor = strip(&sheet);
                let is_post = |t: &&Text| t.bold && t.content == "2" && t.at.y > floor;
                let (from, to) = sheet.texts.iter().find(is_post).unwrap().bounds();
                let at = (from.midpoint(to) - low) * sheet.scale;
                assert!((at.x - 150.0).abs() < 50.0, "{at}");
                assert!((at.y - 500.0).abs() > 50.0, "{at}");
            }
        }
    }
}

#[test]
fn a_section_cuts_beams_where_they_are() {
    // The truss at X = 3000, seen from the left. The rafter rises by 35 degrees from 200, so its
    // upper edge is at 200 + 3000 tan 35 = 2300.62 and it is 200 / cos 35 = 244.15 high there. The
    // lower edge of the strut falls by 45 degrees to 500 at the post at 3920, so it is at 1420 here;
    // 120 square to it are 169.71 upright.
    let view = section(Direction::Left, v(3000.0, 0.0, 0.0), None);
    let sheet = single(truss(), view, Paper::A3);
    let (low, _) = picture(&sheet);
    let cuts = of_kind(&sheet, LineKind::Cut).into_iter().map(|line| {
        let (from, to) = around(line.iter().map(|p| (*p - low) * sheet.scale));
        [from.x, to.x, from.y, to.y]
    });
    let mut cuts: Vec<[f64; 4]> = cuts.collect();
    cuts.sort_by(|a, b| a[2].total_cmp(&b[2]));
    let expected = [
        [0.0, 160.0, 0.0, 200.0],
        [20.0, 140.0, 1420.0, 1589.71],
        [0.0, 160.0, 2056.47, 2300.62],
    ];
    assert_eq!(cuts.len(), expected.len());
    for (cut, expected) in cuts.iter().zip(expected) {
        let is_near = cut.iter().zip(expected).all(|(a, b)| (a - b).abs() < 0.01);
        assert!(is_near, "{cut:?} is not {expected:?}");
    }
}

#[test]
fn a_section_shows_the_right_parts() {
    let front = |y: f64| section(Direction::Front, v(0.0, y, 0.0), None);
    let left = |depth: f64| section(Direction::Left, v(700.0, 0.0, 0.0), Some(depth));
    let frame = [
        "10", "11", "11", "12", "12", "12", "12", "12", "12", "12", "12", "13", "14", "15", "16",
    ];
    for (view, numbers, faces) in [
        // Between sheets and studs: nothing is cut, and the sheets are gone.
        (front(15.0), &frame[..], 0),
        // Within the sheets: they hide the frame, for the window is as large as the opening in it.
        (front(10.0), &["20", "20", "21", "22", "23"], 5),
        // Through the timber: all of it is cut along the grain, level or upright.
        (front(100.0), &frame, 15),
        // Across, just behind the second stud: the sill plate, both top plates and the sheet. The
        // next stud begins 550 farther on and the window sill 610.
        (left(500.0), &["10", "11", "11", "21"], 4),
        (left(600.0), &["10", "11", "11", "12", "21"], 4),
    ] {
        let sheet = single(wall(), view.clone(), Paper::A1);
        let mut labels = texts(&sheet, true);
        labels.retain(|text| text.parse::<u32>().is_ok());
        assert_eq!(labels, numbers, "{view:?}");
        let cuts = of_kind(&sheet, LineKind::Cut);
        assert_eq!(cuts.len(), faces, "{view:?}");
        // Every cut face is hatched, and nothing else.
        let mut lines = of_kind(&sheet, LineKind::Hatch);
        for cut in cuts {
            let (low, high) = around(cut.iter().copied());
            let before = lines.len();
            lines.retain(|line| {
                let (from, to) = around(line.iter().copied());
                !(from.cmpge(low - NEAR).all() && to.cmple(high + NEAR).all())
            });
            assert!(lines.len() < before, "{view:?}: {low} to {high}");
        }
        assert!(lines.is_empty(), "{view:?}");
    }
}

#[test]
fn every_material_has_its_own_hatching() {
    use Direction::{Front, Left, Top};
    use Filling::*;
    // A block 1000 wide and 400 high, at 1:5, so 200 x 80 mm. Its grain runs level. From above and from the left
    // the cut goes through its thickness of 100, which is 20 mm on the paper; from the front it opens the block
    // flat. Expected are the directions of the lines in degrees, the length of all lines, and the area filled
    // black.
    let block = |thickness: f64| {
        let outline = solid::rectangle(DVec2::ZERO, DVec2::new(1000.0, 400.0));
        sheet(("", "Block"), &outline, 0.0, thickness)
    };
    let (narrow, flat) = (200.0 * 20.0, 200.0 * 80.0);
    // Broken lines have strokes of 14 with gaps of 1.6, those of concrete 1.7 with 0.9.
    let (grain, short) = (14.0 / 15.6, 1.7 / 2.6);
    for (filling, thickness, view, ways, ink, black) in [
        // 10 strips along the grain: 5 full lines and 4 broken ones between them.
        (
            Timber,
            100.0,
            Top,
            &[0][..],
            200.0 * (5.0 + 4.0 * grain),
            0.0,
        ),
        (Timber, 100.0, Left, &[45], 20.0 * 80.0 / 1.9, 0.0),
        // Three lamellas of 33.3, 6.67 on the paper: 2 joints, and in each lamella 2 broken lines.
        (Glued, 100.0, Top, &[0], 200.0 * (2.0 + 6.0 * grain), 0.0),
        (
            Glued,
            100.0,
            Left,
            &[45, 90, 135],
            80.0 * 2.0 + 20.0 * 80.0 / 1.9,
            0.0,
        ),
        // Half of the thickness apart, but not more than 2.4.
        (Sheet, 100.0, Top, &[103], narrow / 2.4, 0.0),
        (Sheet, 15.0, Top, &[103], 200.0 * 3.0 / 1.5, 0.0),
        (Sheet, 100.0, Front, &[135], flat / 3.0, 0.0),
        (
            Mineral,
            100.0,
            Top,
            &[45],
            narrow / 3.6 * (1.0 + short),
            0.0,
        ),
        (Covering, 100.0, Top, &[45, 135], 2.0 * narrow / 2.6, 0.0),
        (Metal, 100.0, Top, &[45], 2.0 * narrow / 2.4, 0.0),
        // In three rows a group every 7, of strokes that rise by 4.2, 2.52 and 2.52.
        (
            Glass,
            100.0,
            Top,
            &[45],
            3.0 * 200.0 / 7.0 * 9.24 * 2f64.sqrt(),
            0.0,
        ),
        (Other, 100.0, Top, &[65], narrow / 2.6, 0.0),
        // Thin on the paper: 1 mm of steel, a foil and 0.6 mm of a sheet are black, 1 mm of a sheet is empty.
        (Metal, 5.0, Top, &[], 0.0, 200.0),
        (Membrane, 1.0, Top, &[], 0.0, 40.0),
        (Sheet, 3.0, Top, &[], 0.0, 120.0),
        (Sheet, 5.0, Top, &[], 0.0, 0.0),
    ] {
        let what = format!("{filling:?} {thickness} {view:?}");
        let part = PlanPart {
            filling,
            ..block(thickness)
        };
        let drawn = single(
            vec![part],
            section(view, v(500.0, thickness / 2.0, 200.0), None),
            Paper::A4,
        );
        assert_eq!(drawn.scale, 5.0, "{what}");
        let lines = of_kind(&drawn, LineKind::Hatch);
        let mut found: Vec<i32> = lines
            .iter()
            .map(|line| (line[1] - line[0]).to_angle().to_degrees().round() as i32)
            .map(|way| way.rem_euclid(180))
            .collect();
        found.sort_unstable();
        found.dedup();
        assert_eq!(found, ways, "{what}");
        let length = length(&drawn, LineKind::Hatch) / drawn.scale;
        assert!(
            (length - ink).abs() <= 0.04 * ink,
            "{what}: {length}, not {ink}"
        );
        let area = |[a, b, c, d]: &[DVec2; 4]| (*c - *a).perp_dot(*d - *b) / 2.0;
        let filled: f64 = drawn.areas.iter().map(|own| area(&own.corners)).sum();
        assert!((filled - black).abs() < 1e-3, "{what}: {filled}");
    }
}

/// The lines of neighbours slant to different sides, so that one sees where one ends.
#[test]
fn neighbours_of_one_material_are_told_apart() {
    let block = |x: f64| {
        beam(
            ("", "Riegel"),
            v(x, 0.0, 0.0),
            v(x + 100.0, 900.0, 200.0),
            DVec3::Y,
        )
    };
    let parts = vec![block(0.0), block(100.0)];
    let sheet = single(
        parts,
        section(Direction::Front, v(0.0, 300.0, 0.0), None),
        Paper::A4,
    );
    let (low, high) = picture(&sheet);
    let mut lines = of_kind(&sheet, LineKind::Hatch);
    // Level lines of the paper would be 0; the two sides are told by the sign.
    let rises = |line: &&[DVec2]| (line[1] - line[0]).to_angle().tan() > 0.0;
    lines.retain(|line| rises(line) == (line[0].midpoint(line[1]).x < low.midpoint(high).x));
    assert!(lines.len() == of_kind(&sheet, LineKind::Hatch).len() && lines.len() > 10);
}

#[test]
fn insulation_is_a_wave_and_gypsum_dotted() {
    // 200 x 20 mm on the paper, as above.
    let outline = solid::rectangle(DVec2::ZERO, DVec2::new(1000.0, 400.0));
    let drawn = |filling: Filling| {
        let part = PlanPart {
            filling,
            ..sheet(("", "Block"), &outline, 0.0, 100.0)
        };
        single(
            vec![part],
            section(Direction::Top, v(0.0, 50.0, 200.0), None),
            Paper::A4,
        )
    };
    let of_wool = drawn(Filling::Insulation);
    let waves = of_kind(&of_wool, LineKind::Hatch);
    let (low, high) = around(waves[0].iter().copied());
    // One wave from end to end, 0.88 of the thickness high, with a turn every 13 mm.
    assert_eq!((waves.len(), of_wool.areas.len()), (1, 0));
    assert!(
        (high - low - DVec2::new(200.0, 17.6)).length() < 0.05,
        "{low} {high}"
    );
    let middle = low.midpoint(high).y;
    let rises = waves[0]
        .windows(2)
        .filter(|p| p[0].y < middle && p[1].y >= middle);
    assert!((15..=16).contains(&rises.count()));

    let of_gypsum = drawn(Filling::Gypsum);
    assert!(of_kind(&of_gypsum, LineKind::Hatch).is_empty());
    // One in each square of 1.5, but those that would touch the outline.
    let squares = 200.0 * 20.0 / (1.5 * 1.5);
    let share = of_gypsum.areas.len() as f64 / squares;
    assert!((0.85..=1.0).contains(&share), "{share}");
    // In a DXF file they lie on the layer of the hatching, which the file has to name.
    let dxf = String::from_utf8_lossy(&to_dxf(&of_gypsum)).into_owned();
    assert_eq!(
        dxf.matches("SOLID\r\n  8\r\nHATCH\r\n").count(),
        of_gypsum.areas.len()
    );
    assert!(dxf.contains("LAYER\r\n  2\r\nHATCH\r\n"));
    let svg = to_svg(&of_gypsum);
    assert!(svg.matches("\"FILL\"").count() > of_gypsum.areas.len());
}

#[test]
fn other_views_show_where_a_section_runs() {
    let views = vec![
        PlanView::new(Direction::Front),
        section(Direction::Left, v(3000.0, 0.0, 0.0), None),
        section(Direction::Top, v(0.0, 0.0, 100.0), None),
    ];
    let sheet = plan(&input(truss(), views), Paper::A2);
    let title = |text: &str| sheet.texts.iter().find(|t| t.content == text).unwrap().at;
    let (beside, below) = (title("Section A–A").x, title("Section B–B").y);
    // The first view stands left of the second and above the third.
    let is_first = |p: &DVec2| p.x < beside && p.y > below;
    let edges = of_kind(&sheet, LineKind::Edge).into_iter().flatten();
    let (low, high) = around(edges.copied().filter(is_first));
    assert!(((high - low) * sheet.scale - DVec2::new(8000.0, 3000.0)).length() < 1e-3);
    // A stands upright at 3000 and looks to the right, B lies 100 above the foot and looks down.
    // Each has a stroke and an arrow at both ends, outside the view.
    let places = |points: Vec<DVec2>, along: DVec2, at: f64| -> usize {
        let is_outside = |p: &DVec2| p.cmplt(low).any() || p.cmpgt(high).any();
        let is_there = |p: &DVec2| ((*p - low).dot(along) - at).abs() < 1e-3;
        let points = points
            .iter()
            .filter(|p| is_first(p) && is_outside(p) && is_there(p));
        points.count()
    };
    let strokes: Vec<DVec2> = of_kind(&sheet, LineKind::Cut).concat();
    let arrows = sheet.fills.iter().filter(|fill| fill.points.len() == 3);
    let tips: Vec<DVec2> = arrows.map(|fill| fill.points[0]).collect();
    for (along, at, look) in [(DVec2::X, 3000.0, 4.4), (DVec2::Y, 100.0, -4.4)] {
        let at = at / sheet.scale;
        assert_eq!(
            places(strokes.clone(), along, at),
            4,
            "strokes along {along}"
        );
        assert_eq!(places(tips.clone(), along, at + look), 2, "{along}");
    }
    // Both letters stand at both ends in the two other views.
    for letter in ["A", "B"] {
        let found = sheet.texts.iter().filter(|t| t.content == letter);
        assert_eq!(found.count(), 4, "{letter}");
    }
}

/// Marks of sections that lie close together, by their places and the ways they look. Each letter stands nearer to its own
/// line than to any other and touches no letter, stroke or arrow, each line has one arrow that touches no other one, and
/// both ends look alike. Between lines 1 mm to 16 mm apart on the paper all cases of `traces.rs` occur.
#[test]
fn letters_of_close_sections_stand_at_their_own_lines() {
    let towards: &[f64] = &[1.0, -1.0];
    let apart: &[f64] = &[-1.0, 1.0];
    let cases = [
        towards,
        apart,
        &[1.0, 1.0],
        &[1.0, -1.0, 1.0],
        &[-1.0, 1.0, -1.0],
    ];
    for (looks, off, scale, is_level) in cases.iter().flat_map(|looks| {
        let offs = [100.0_f64, 300.0, 440.0, 800.0].into_iter();
        offs.flat_map(move |off| {
            [
                (50.0_f64, false),
                (100.0, false),
                (50.0, true),
                (100.0, true),
            ]
            .map(|(scale, is_level)| (*looks, off, scale, is_level))
        })
    }) {
        let what = format!("{looks:?} {off} 1:{scale} {is_level}");
        // The way across the lines, and along them.
        let (across, along) = if is_level {
            (DVec2::Y, DVec2::X)
        } else {
            (DVec2::X, DVec2::Y)
        };
        let names = ["A", "B", "C"];
        let mut view = PlanView::new(Direction::Top);
        (view.numbers, view.dimensions) = (false, Dimensions::None);
        view.traces = (0_i32..)
            .zip(looks.iter().zip(names))
            .map(|(index, (look, name))| {
                let at = across * (1000.0 + off * f64::from(index));
                (
                    name.into(),
                    Plane::new(at.extend(0.0), -(across * *look).extend(0.0)).unwrap(),
                )
            })
            .collect();
        let board = beam(
            ("1", "Slab"),
            v(0.0, 0.0, 0.0),
            v(6000.0, 6000.0, 200.0),
            DVec3::X,
        );
        let mut input = input(vec![board], vec![view]);
        input.largest_scale = Some(scale);
        let sheet = plan(&input, Paper::A1);
        assert_eq!(sheet.scale.to_bits(), scale.to_bits(), "{what}");
        let (low, high) = around(
            of_kind(&sheet, LineKind::Edge)
                .into_iter()
                .flatten()
                .copied(),
        );
        let line = |index: usize| {
            let index = f64::from(u8::try_from(index).unwrap());
            low.dot(across) + (1000.0 + off * index) / scale
        };
        let mut ends = Vec::new();
        for is_far in [false, true] {
            let out = |p: DVec2| {
                if is_far {
                    (p - high).dot(along)
                } else {
                    (low - p).dot(along)
                }
            };
            let strokes = of_kind(&sheet, LineKind::Cut)
                .into_iter()
                .filter(|l| out(l[1]) > 0.0);
            let strokes: Vec<_> = strokes.map(|l| (l[0], l[1])).collect();
            // In the title block there are some too, far below.
            let is_near = |l: &&[DVec2]| (0.0..30.0).contains(&out(l[0]));
            let arrows = of_kind(&sheet, LineKind::Dimension).into_iter();
            let arrows: Vec<_> = arrows.filter(is_near).map(|l| (l[0], l[1])).collect();
            assert_eq!(
                (strokes.len(), arrows.len()),
                (looks.len(), looks.len()),
                "{what}"
            );
            let mut end = Vec::new();
            for (index, (look, name)) in looks.iter().zip(names).enumerate() {
                let is_own = |t: &&Text| t.content == name && out(t.at) > 0.0;
                let letter: Vec<_> = sheet.texts.iter().filter(is_own).collect();
                assert_eq!(letter.len(), 1, "{what} {name}");
                let (a, b) = letter[0].bounds();
                let to = |line: f64| ((a + b).dot(across) / 2.0 - line).abs();
                let nearest = (0..looks.len())
                    .filter(|o| *o != index)
                    .map(|o| to(line(o)));
                assert!(
                    to(line(index)) < nearest.fold(f64::MAX, f64::min),
                    "{what} {name}"
                );
                let mut all = strokes.iter().chain(&arrows);
                assert!(
                    !all.any(|(p, q)| crosses(*p, *q, a, b)),
                    "{what}: a line in {name}"
                );
                let mut texts = sheet
                    .texts
                    .iter()
                    .filter(|t| *t != letter[0])
                    .map(Text::bounds);
                assert!(
                    !texts.any(|(c, d)| a.cmplt(d).all() && c.cmplt(b).all()),
                    "{what} {name}"
                );
                let is_there = |(foot, tip): &&(DVec2, DVec2)| {
                    (foot.dot(across) - line(index)).abs() < 1e-6
                        && (tip - foot).dot(across) * look > 0.0
                };
                let arrow = arrows.iter().find(is_there).unwrap();
                let others = arrows.iter().filter(|other| *other != arrow);
                let mut others = others.map(|(p, q)| (p.min(*q) - 0.3, p.max(*q) + 0.3));
                assert!(
                    !others.any(|(c, d)| crosses(arrow.0, arrow.1, c, d)),
                    "{what} {name}"
                );
                let place = [
                    (a + b).dot(across) / 2.0,
                    arrow.1.dot(across),
                    out((a + b) / 2.0),
                    out(arrow.0),
                ];
                end.extend(place);
            }
            ends.push(end);
        }
        let mut pairs = ends[0].iter().zip(&ends[1]);
        assert!(pairs.all(|(a, b)| (a - b).abs() < 1e-6), "{what}: {ends:?}");
        // Without a dimension the strokes begin 1 mm beside the view. Lines that look away from each other stand as always:
        // the arrow leaves at 3.4 and is 4.4 long.
        if *looks == *apart {
            let tips = [ends[0][1], ends[0][5]];
            let usual = [line(0) - 4.4, line(1) + 4.4];
            assert!(
                (tips[0] - usual[0]).abs() < 1e-6 && (tips[1] - usual[1]).abs() < 1e-6,
                "{what}"
            );
            assert!(
                (ends[0][3] - 4.4).abs() < 1e-6 && (ends[0][7] - 4.4).abs() < 1e-6,
                "{what}"
            );
        }
        // 440 at 1:100 are 4.4 mm. The arrow of A stops 0.5 before the stroke of B, and the arrow of B leaves one row
        // higher: 1.2 to the end of the stroke, 0.8 to the letter, 3 for that and 0.6 make 5.6.
        if *looks == *towards && off == 440.0 && scale == 100.0 && !is_level {
            assert!((ends[0][1] - line(0) - 3.9).abs() < 1e-6, "{ends:?}");
            assert!((ends[0][7] - ends[0][3] - 5.6).abs() < 1e-6, "{ends:?}");
            assert!((ends[0][0] - line(0)).abs() < 1e-6, "{ends:?}");
        }
    }
}

/// Four lines side by side, slanting ones whose strokes begin at different heights, and two that cross.
#[test]
fn letters_of_slanting_and_crossing_sections_stand_at_their_own_lines() {
    let turned = |degrees: f64| DVec2::from_angle(degrees.to_radians());
    let slant = turned(23.0);
    let row = |look: DVec2, offs: &[f64], signs: &[f64]| -> Vec<(DVec2, DVec2)> {
        let lines = offs.iter().zip(signs);
        lines
            .map(|(off, sign)| (look * *off, look * *sign))
            .collect()
    };
    let crossing = vec![(DVec2::ZERO, -turned(-3.0)), (DVec2::ZERO, turned(3.0))];
    let four = [-150.0, -50.0, 50.0, 150.0];
    let cases = [
        (50.0_f64, row(slant, &[-50.0, 50.0], &[-1.0, -1.0])),
        (50.0, row(slant, &[-50.0, 50.0], &[1.0, -1.0])),
        (100.0, row(slant, &[-300.0, 0.0, 300.0], &[-1.0, 1.0, -1.0])),
        (100.0, row(slant, &[-300.0, 0.0, 300.0], &[1.0, -1.0, 1.0])),
        (100.0, row(DVec2::X, &four, &[-1.0, 1.0, -1.0, 1.0])),
        (50.0, row(slant, &four, &[1.0, 1.0, -1.0, -1.0])),
        (100.0, crossing),
    ];
    for (number, (scale, lines)) in cases.into_iter().enumerate() {
        let names = ["A", "B", "C", "D"];
        let mut view = PlanView::new(Direction::Top);
        (view.numbers, view.dimensions) = (false, Dimensions::None);
        let traces = names.into_iter().zip(&lines).map(|(name, (at, look))| {
            let at = DVec2::new(3000.0, 2000.0) + *at;
            (
                name.into(),
                Plane::new(at.extend(0.0), -look.extend(0.0)).unwrap(),
            )
        });
        view.traces = traces.collect();
        let board = beam(
            ("1", "Slab"),
            v(0.0, 0.0, 0.0),
            v(6000.0, 4000.0, 200.0),
            DVec3::X,
        );
        let mut input = input(vec![board], vec![view]);
        input.largest_scale = Some(scale);
        let sheet = plan(&input, Paper::A1);
        assert_eq!(sheet.scale.to_bits(), scale.to_bits(), "{number}");
        let edges = of_kind(&sheet, LineKind::Edge);
        let (low, high) = around(edges.into_iter().flatten().copied());
        let middle = (low + high) / 2.0;
        let is_near = |p: DVec2| {
            let off = (p - middle).abs() - (high - low) / 2.0;
            off.max_element() > 0.0 && off.max_element() < 40.0
        };
        let two = |l: &[DVec2]| (l[0], l[1]);
        let strokes = of_kind(&sheet, LineKind::Cut).into_iter().map(two);
        let strokes: Vec<_> = strokes.filter(|l| is_near(l.0)).collect();
        let arrows = of_kind(&sheet, LineKind::Dimension).into_iter().map(two);
        let arrows: Vec<_> = arrows.filter(|l| is_near(l.0)).collect();
        let count = 2 * lines.len();
        assert_eq!((strokes.len(), arrows.len()), (count, count), "{number}");
        let to = |p: DVec2, (at, look): &(DVec2, DVec2)| (p - middle - *at / scale).dot(*look);
        for (name, own) in names.into_iter().zip(&lines) {
            let is_own = |t: &&Text| t.content == name && is_near(t.at);
            let letters: Vec<_> = sheet.texts.iter().filter(is_own).collect();
            assert_eq!(letters.len(), 2, "{number} {name}");
            let places = letters.iter().map(|letter| {
                let (a, b) = letter.bounds();
                let at = (a + b) / 2.0;
                for other in lines.iter().filter(|other| *other != own) {
                    let (own, other) = (to(at, own).abs(), to(at, other).abs());
                    assert!(own < other, "{number} {name}: {own} from its line, {other}");
                }
                let mut all = strokes.iter().chain(&arrows);
                let is_struck = all.any(|(p, q)| crosses(*p, *q, a, b));
                assert!(!is_struck, "{number}: a line in {name}");
                to(at, own)
            });
            let places: Vec<_> = places.collect();
            // Both ends alike.
            assert!((places[0] - places[1]).abs() < 1e-6, "{number} {name}");
        }
    }
}

#[test]
fn views_from_the_side_stand_at_equal_heights() {
    // Cut at Y = 180 only the block is left, which begins 500 above the foot of the post.
    let views = vec![
        PlanView::new(Direction::Front),
        section(Direction::Front, v(0.0, 180.0, 0.0), None),
    ];
    let sheet = plan(&input(board_and_post(), views), Paper::A3);
    let title = sheet.texts.iter().find(|t| t.content == "Section A–A");
    let beside = title.unwrap().at.x;
    let lowest = |is_first: bool| {
        let edges = of_kind(&sheet, LineKind::Edge).into_iter().flatten();
        let own = edges.copied().filter(|p| (p.x < beside) == is_first);
        around(own).0.y
    };
    let lift = (lowest(false) - lowest(true)) * sheet.scale;
    assert!((lift - 500.0).abs() < 1e-3, "{lift}");
}

/// Whether a straight line runs through a box.
fn crosses(a: DVec2, b: DVec2, low: DVec2, high: DVec2) -> bool {
    let (mut from, mut to) = (0.0_f64, 1.0_f64);
    for way in [DVec2::X, DVec2::Y] {
        let (start, step) = (a.dot(way), (b - a).dot(way));
        let (low, high) = (low.dot(way), high.dot(way));
        if step.abs() < 1e-9 {
            if start <= low || start >= high {
                return false;
            }
            continue;
        }
        let (enter, leave) = ((low - start) / step, (high - start) / step);
        from = from.max(enter.min(leave));
        to = to.min(enter.max(leave));
    }
    from < to
}

/// No text touches another, everything lies inside the frame, no line runs through a part number,
/// and what is missing is said.
fn check_texts(sheet: &Sheet, size: DVec2, what: &str) {
    assert_eq!(sheet.size, size);
    let (least, most) = (DVec2::splat(10.0 - NEAR), size - 10.0 + NEAR);
    let is_inside = |(low, high): (DVec2, DVec2)| low.cmpge(least).all() && high.cmple(most).all();
    for line in &sheet.lines {
        let is_inside = is_inside(around(line.points.iter().copied()));
        assert!(is_inside, "{what}: {:?} leaves the frame", line.kind);
    }
    let floor = strip(sheet);
    for (index, a) in sheet.texts.iter().enumerate() {
        let (low, high) = a.bounds();
        assert!(is_inside((low, high)), "{what}: {} is outside", a.content);
        for b in &sheet.texts[index + 1..] {
            let (from, to) = b.bounds();
            let apart = low.cmpge(to).any() || high.cmple(from).any();
            assert!(apart, "{what}: {} touches {}", a.content, b.content);
        }
        if a.bold && a.at.y > floor {
            for line in &sheet.lines {
                let is_crossed = |p: &[DVec2]| crosses(p[0], p[1], low, high);
                let crossed = line.points.windows(2).any(is_crossed);
                assert!(!crossed, "{what}: {:?} through {}", line.kind, a.content);
            }
        }
    }
    let noted = sheet
        .texts
        .iter()
        .any(|t| t.content.contains("without room"));
    assert_eq!(noted, sheet.omitted > 0, "{what}");
}

#[test]
fn numbers_stand_on_their_parts_and_free_of_everything() {
    // Rows of studs, close and far, with short and long numbers.
    let studs = |count: u32, spacing: f64, width: f64, long: bool| -> Vec<PlanPart> {
        let stud = |i: u32| {
            let number = if long {
                format!("OG-{}", 100 + i)
            } else {
                (i % 7 + 1).to_string()
            };
            let x = f64::from(i) * spacing;
            let height = 2000.0 + 150.0 * f64::from(i % 4);
            let (from, to) = (v(x, 0.0, 0.0), v(x + width, 100.0, height));
            beam((&number, "Stiel"), from, to, DVec3::Z)
        };
        (0..count).map(stud).collect()
    };
    let front = || PlanView::new(Direction::Front);
    let cut = |y: f64| section(Direction::Front, v(0.0, y, 0.0), None);
    // How many parts are seen, and how many different upright axes they have.
    for (name, parts, view, shown, axes) in [
        ("truss", truss(), front(), 6, 1),
        ("wall", wall(), cut(15.0), 15, 9),
        // One side of the roof: 13 rafters, 3 posts, the ridge purlin and a wall plate. The middle
        // post stands under a rafter.
        ("roof", roof(), cut(4000.0), 18, 15),
        ("wide", studs(8, 700.0, 160.0, false), front(), 8, 8),
        ("narrow", studs(12, 400.0, 40.0, true), front(), 12, 12),
        ("close", studs(40, 90.0, 60.0, false), front(), 40, 40),
        ("full", studs(200, 45.0, 30.0, true), front(), 200, 200),
    ] {
        // The box of every part as seen from the front.
        let boxes: Vec<(&str, (DVec2, DVec2))> = parts
            .iter()
            .map(|part| {
                let corners = part.mesh.positions.iter();
                let corners = corners.map(|p| part.frame.point_to_world(*p));
                let corners = corners.map(|p| DVec2::new(p.x, p.z));
                (part.part_number.as_str(), around(corners))
            })
            .collect();
        let (corner, _) = around(boxes.iter().map(|(_, (low, _))| *low));
        for paper in [Paper::A4, Paper::A3, Paper::A2, Paper::A1] {
            let what = format!("{name} on {paper:?}");
            let sheet = single(parts.clone(), view.clone(), paper);
            check_texts(&sheet, paper.size(), &what);
            let (low, _) = picture(&sheet);
            let is_on = |number: &str, at: DVec2| {
                let at = corner + (at - low) * sheet.scale;
                boxes.iter().any(|(own, (from, to))| {
                    *own == number && at.cmpge(*from).all() && at.cmple(*to).all()
                })
            };
            let leaders = of_kind(&sheet, LineKind::Dimension);
            let mut count = 0;
            let floor = strip(&sheet);
            let is_label = |t: &&Text| boxes.iter().any(|(number, _)| *number == t.content);
            for label in sheet.texts.iter().filter(|t| t.bold && t.at.y > floor) {
                if !is_label(&label) {
                    continue;
                }
                count += 1;
                // Either it stands on the part, or a line leads there.
                let (from, to) = label.bounds();
                let is_led = leaders.iter().any(|line| {
                    let end = line[line.len() - 1];
                    let is_close = end.cmpge(from - 1.0).all() && end.cmple(to + 1.0).all();
                    line.len() == 2 && is_close && is_on(&label.content, line[0])
                });
                let belongs = is_led || is_on(&label.content, from.midpoint(to));
                assert!(belongs, "{what}: {} is on no part", label.content);
            }
            assert!(count <= shown, "{what}: {count}");
            // What is missing is counted.
            let measured = ticks(&sheet)[0].len();
            assert!(
                count + measured + sheet.omitted >= shown + axes,
                "{what}: only {count} numbers and {measured} axes"
            );
        }
    }
}

#[test]
fn several_views_share_a_sheet_without_touching() {
    let all = |hidden: bool| -> Vec<PlanView> {
        let directions = [
            Direction::Front,
            Direction::Right,
            Direction::Top,
            Direction::Isometric,
        ];
        let view = |direction| PlanView {
            hidden,
            numbers: true,
            ..PlanView::new(direction)
        };
        directions.map(view).to_vec()
    };
    let cut = |at: DVec3| -> Vec<PlanView> {
        let directions = [Direction::Front, Direction::Left, Direction::Top];
        directions
            .map(|direction| section(direction, at, None))
            .to_vec()
    };
    for (name, parts, at) in [
        ("truss", truss(), v(3000.0, 80.0, 100.0)),
        ("wall", wall(), v(1500.0, 15.0, 1500.0)),
        ("roof", roof(), v(4900.0, 4000.0, 2000.0)),
        ("floor", floor(), v(3000.0, 2000.0, 100.0)),
    ] {
        for (paper, orientation) in [
            (Paper::A4, Landscape),
            (Paper::A4, Upright),
            (Paper::A3, Landscape),
            (Paper::A3, Upright),
            (Paper::A2, Landscape),
            (Paper::A1, Landscape),
            (Paper::A0, Landscape),
        ] {
            for (kind, views) in [
                ("open", all(false)),
                ("dashed", all(true)),
                ("cut", cut(at)),
            ] {
                // Even at 1:200 the smallest sheet has no room for three sections of a whole roof.
                if (name, kind, paper) == ("roof", "cut", Paper::A4) {
                    continue;
                }
                let count = views.len();
                let on = SheetSettings {
                    orientation,
                    ..settings(paper)
                };
                let sheet = plan_sheet(&input(parts.clone(), views), &on).unwrap();
                let what = format!("{name} {kind} on {paper:?}, {orientation:?}");
                let is_upright = orientation == Upright;
                let size = paper.size();
                check_texts(
                    &sheet,
                    if is_upright {
                        DVec2::new(size.y, size.x)
                    } else {
                        size
                    },
                    &what,
                );
                // Every view says its scale.
                let scales = texts(&sheet, false);
                let scales = scales.iter().filter(|text| text.starts_with("1:"));
                assert_eq!(scales.count(), count, "{what}");
            }
        }
    }
}

#[test]
fn the_largest_scale_that_fits_is_taken() {
    let front = || PlanView::new(Direction::Front);
    // Inside the frame a sheet is 20 smaller, and the strip below takes 46. Dimensions and name need
    // about 25 in width and 35 in height.
    let post = |height: f64| {
        let post = beam(
            ("1", "Post"),
            DVec3::ZERO,
            v(100.0, 100.0, height),
            DVec3::Z,
        );
        vec![post]
    };
    for (parts, paper, orientation, scale, is_upright) in [
        // 8000 are 160 of 277 at 1:50 and 320 at 1:25, 320 of 400 at 1:25, 400 of 574 at 1:20, 800 of 1169 at 1:10.
        (truss(), Paper::A4, Landscape, 50.0, false),
        (truss(), Paper::A3, Landscape, 25.0, false),
        (truss(), Paper::A2, Landscape, 20.0, false),
        (truss(), Paper::A0, Landscape, 10.0, false),
        // The upright A3 is as wide as the A4. Which way it lies by itself is that with the larger scale.
        (truss(), Paper::A3, Upright, 50.0, true),
        (truss(), Paper::A3, Auto, 25.0, false),
        // 5000 are 500 of 821 at 1:10 and 1000 at 1:5.
        (wall(), Paper::A1, Landscape, 10.0, false),
        // 1000 high are 200 at 1:5, too much for the 144 on A4, not for the 354 on A2.
        (board_and_post(), Paper::A4, Landscape, 10.0, false),
        (board_and_post(), Paper::A2, Landscape, 5.0, false),
        // 4400 high are 88 of 144 at 1:50 and 176 at 1:25; an upright A4 has 231, but no room for the part list.
        (post(4400.0), Paper::A4, Upright, 25.0, true),
        (post(4400.0), Paper::A4, Auto, 50.0, false),
        // 7000 high are 140 of 231 at 1:50, 280 of 354 at 1:25 on the upright A3, which has room for the list.
        (post(7000.0), Paper::A3, Landscape, 50.0, false),
        (post(7000.0), Paper::A3, Auto, 25.0, true),
        // 3000 high are 600 at 1:5, the largest scale there is, and A0 has 775 as it lies.
        (post(3000.0), Paper::A0, Auto, 5.0, false),
    ] {
        let on = SheetSettings {
            orientation,
            ..settings(paper)
        };
        let sheet = plan_sheet(&input(parts, vec![front()]), &on).unwrap();
        let found = (sheet.scale, sheet.size.y > sheet.size.x);
        assert_eq!(found, (scale, is_upright), "{paper:?}, {orientation:?}");
    }
    // 100 m are 500 at 1:200.
    let long = beam(("1", "Kette"), DVec3::ZERO, v(1e5, 100.0, 100.0), DVec3::X);
    let result = plan_sheet(&input(vec![long], vec![front()]), &settings(Paper::A4));
    assert_eq!(result, Err(DrawingError::DoesNotFit));
}

/// Each plan is a box of 12 000 by 3000 seen from the front, 120 by 30 at 1:100. Every other one begins 1000 higher. An A4
/// has 275 for two in a row and 188 for one if it is upright.
#[test]
fn plans_that_share_a_sheet_stand_level_in_even_rows() {
    let plans = [0.0, 1000.0, 0.0, 1000.0].map(|foot| {
        let ends = (v(0.0, 0.0, foot), v(12_000.0, 100.0, foot + 3000.0));
        let view = PlanView {
            dimensions: Dimensions::None,
            numbers: false,
            ..PlanView::new(Direction::Front)
        };
        PlanInput {
            remarks: vec![format!("All alike. Foot at {foot}.")],
            largest_scale: Some(100.0),
            without_list: true,
            ..input(
                vec![beam(("1", "Box"), ends.0, ends.1, DVec3::X)],
                vec![view],
            )
        }
    });
    let seen = plans
        .each_ref()
        .map(|own| SeenPlan::new(Arc::new(own.clone()), Language::English).unwrap());
    let head = SheetHead {
        name: "Four".into(),
        ..SheetHead::default()
    };
    for (orientation, columns) in [(Landscape, 2), (Upright, 1), (Auto, 2)] {
        let on = SheetSettings {
            orientation,
            ..settings(Paper::A4)
        };
        let sheet = shared_sheet(&seen.each_ref(), &head, &on).unwrap();
        assert_eq!(sheet.scale, 100.0, "{orientation:?}");
        // The left ends of the long edges, and of these the lower ones.
        let edges = of_kind(&sheet, LineKind::Edge);
        let segments = edges.iter().flat_map(|line| line.windows(2));
        let long = segments.map(|ends| (ends[0].min(ends[1]), ends[0].max(ends[1])));
        let long = long.filter(|(low, high)| (high.x - low.x - 120.0).abs() < 1e-6);
        let ends: Vec<DVec2> = long.map(|(low, _)| low).collect();
        let is_foot = |at: &&DVec2| {
            let above = **at + DVec2::Y * 30.0;
            ends.iter().any(|other| (*other - above).length() < 1e-6)
        };
        let mut feet: Vec<DVec2> = ends.iter().filter(is_foot).copied().collect();
        feet.sort_by(|a, b| b.y.total_cmp(&a.y));
        assert_eq!(feet.len(), 4, "{orientation:?}: {ends:?}");
        if columns == 2 {
            // The one that begins higher comes first here, and stands on the right.
            for row in feet.chunks(2) {
                assert!((row[0].y - row[1].y - 10.0).abs() < 1e-6, "{row:?}");
                assert!(row[0].x - row[1].x >= 120.0 + 12.0, "{row:?}");
            }
            assert!((feet[0].x - feet[2].x).abs() < 1e-6, "{feet:?}");
        } else {
            let mut rows = feet.windows(2);
            assert!(
                rows.all(|two| two[0].y - two[1].y >= 30.0 + 12.0),
                "{feet:?}"
            );
        }
        let remark = "All alike. Foot at 0. Foot at 1000.";
        assert!(sheet.texts.iter().any(|text| text.content == remark));
    }
}

fn grid_line(name: &str, at: DVec3, normal: DVec3) -> GridLine {
    GridLine {
        name: name.into(),
        plane: Plane::new(at, normal).unwrap(),
    }
}

/// Five to the first line of a chain, eight from one to the next, and behind the last the lines of the grid.
#[test]
fn the_grid_stands_beyond_the_chains_of_the_caller() {
    for rows in [0_u8, 2] {
        let across = vec![0.0, 1000.0, 8000.0];
        let up = vec![0.0, 1000.0, 3000.0];
        let chains = |own: Vec<f64>| vec![own; usize::from(rows)];
        let marks = Marks {
            rows: [vec![], chains(up), chains(across), vec![]],
            ..Marks::default()
        };
        let input = PlanInput {
            grid: vec![
                grid_line("A", v(0.0, 0.0, 0.0), DVec3::X),
                grid_line("B", v(3000.0, 0.0, 0.0), DVec3::X),
                grid_line("1", v(0.0, 0.0, 0.0), DVec3::Z),
                grid_line("2", v(0.0, 0.0, 2000.0), DVec3::Z),
            ],
            ..input(
                truss(),
                vec![PlanView {
                    marks: Some(marks),
                    dimensions: Dimensions::None,
                    ..PlanView::new(Direction::Front)
                }],
            )
        };
        let sheet = plan(&input, Paper::A2);
        let (_, high) = picture(&sheet);
        let quads = sheet.fills.iter().filter(|fill| fill.points.len() == 4);
        let ticks: Vec<DVec2> = quads
            .map(|q| q.points.iter().sum::<DVec2>() / 4.0 - high)
            .collect();
        let lines = |of: fn(&DVec2) -> f64| {
            let mut lines: Vec<f64> = ticks.iter().map(of).filter(|at| *at > 0.0).collect();
            lines.sort_by(f64::total_cmp);
            lines.dedup_by(|a, b| (*a - *b).abs() < NEAR);
            lines
                .iter()
                .map(|at| (at * 10.0).round() / 10.0)
                .collect::<Vec<_>>()
        };
        let own = [5.0, 13.0].into_iter().take(usize::from(rows));
        let beyond = 8.0 * f64::from(rows);
        let expected = |grid: f64| own.clone().chain([beyond + grid]).collect::<Vec<_>>();
        assert_eq!(lines(|at| at.y), expected(4.1), "above, {rows}");
        assert_eq!(lines(|at| at.x), expected(4.1), "right, {rows}");
        // The circles, 6.4 wide, begin beyond the lines of the grid.
        let circles = of_kind(&sheet, LineKind::Dimension).into_iter();
        let circles = circles
            .filter(|line| line.len() > 8)
            .map(|line| around(line.iter().copied()).0 - high);
        let nearest = circles
            .map(|low| low.max_element())
            .filter(|low| *low > 0.0)
            .fold(f64::MAX, f64::min);
        assert!(
            (nearest - beyond - 4.1 - 7.4 + 3.2).abs() < 0.05,
            "{nearest}"
        );
    }
}

#[test]
fn grid_and_zero_height_come_from_the_project() {
    let input = PlanInput {
        grid: vec![
            grid_line("C", v(8000.0, 0.0, 0.0), DVec3::NEG_X),
            grid_line("A", v(0.0, 0.0, 0.0), DVec3::X),
            grid_line("B", v(3000.0, 500.0, 0.0), DVec3::X),
            // One lies in the picture, one beyond it, one runs askew: they are not drawn.
            grid_line("1", v(0.0, 80.0, 0.0), DVec3::Y),
            grid_line("D", v(9000.0, 0.0, 0.0), DVec3::X),
            grid_line("E", v(4000.0, 0.0, 0.0), v(1.0, 1.0, 0.0)),
        ],
        zero: Some(200.0),
        ..input(truss(), vec![PlanView::new(Direction::Front)])
    };
    let sheet = plan(&input, Paper::A2);
    // The grid measures 3000 and 5000 between its lines. Heights count from the top of the tie beam.
    let expected = [
        "1:20", "3000", "5000", "8000", "3000", "0", "4000", "8000", "-200", "±0", "+2800", "35°",
        "45°",
    ];
    assert_eq!(texts(&sheet, false), sorted(expected.to_vec()));
    let names = ["Front view", "A", "B", "C", "1", "2", "3", "3", "4", "4"];
    assert_eq!(texts(&sheet, true), sorted(names.to_vec()));
    let (low, _) = picture(&sheet);
    let lines = of_kind(&sheet, LineKind::Centre).into_iter();
    let at = lines.map(|line| ((line[0].x - low.x) * sheet.scale).round());
    let mut at: Vec<f64> = at.collect();
    at.sort_by(f64::total_cmp);
    assert_eq!(at, [0.0, 3000.0, 8000.0]);
}

/// The texts left of the title block, row by row.
fn list_rows(sheet: &Sheet) -> Vec<Vec<&str>> {
    let block = sheet.size.x - 10.0 - 138.0;
    let floor = strip(sheet);
    rows_of(sheet, |text| text.at.x < block && text.at.y < floor)
}

fn rows_of(sheet: &Sheet, is_in: impl Fn(&Text) -> bool) -> Vec<Vec<&str>> {
    let mut rows: BTreeMap<i64, Vec<&Text>> = BTreeMap::new();
    for text in &sheet.texts {
        if is_in(text) {
            let row = (-text.at.y * 10.0).round() as i64;
            rows.entry(row).or_default().push(text);
        }
    }
    let rows = rows.into_values().map(|mut row| {
        row.sort_by(|a, b| a.at.x.total_cmp(&b.at.x));
        row.into_iter().map(|text| text.content.as_str()).collect()
    });
    rows.collect()
}

/// The wall has 20 parts: 8 studs (12), 2 of number 11 and 2 of number 20, one each of the other eight.
#[test]
fn only_what_is_to_be_made_counts_as_pieces() {
    use PartState::{Bought, Demolished, Existing, New};
    let mut parts = wall();
    let mark = |parts: &mut Vec<PlanPart>, number: &str, states: &[PartState]| {
        let own = parts.iter_mut().filter(|own| own.part_number == number);
        own.zip(states).for_each(|(own, state)| own.state = *state);
    };
    mark(
        &mut parts,
        "12",
        &[Existing, Existing, Existing, Demolished],
    );
    mark(&mut parts, "11", &[Existing, Demolished]);
    mark(&mut parts, "20", &[Existing, Existing]);
    mark(&mut parts, "21", &[Demolished]);
    mark(&mut parts, "22", &[Bought]);
    let view = || vec![PlanView::new(Direction::Front)];
    let marked = input(parts, view());
    assert_ne!(marked.fingerprint(), input(wall(), view()).fingerprint());
    // Which one of equal timbers is old stands nowhere on the plan, how many of them are old does.
    let states = |states: &[PartState]| {
        let mut parts = wall();
        mark(&mut parts, "11", states);
        input(parts, view()).fingerprint()
    };
    assert_eq!(states(&[New, Existing]), states(&[Existing, New]));
    assert_ne!(states(&[New, Existing]), states(&[Existing, Existing]));
    assert_ne!(states(&[New, Existing]), states(&[New, Bought]));
    // A bolt is made as long as one of its timbers is, and goes with the first that goes.
    for (parts, bolt) in [
        (&[][..], New),
        (&[Demolished, New], New),
        (&[Demolished, Existing], Demolished),
        (&[Existing, Demolished], Demolished),
        (&[Existing, Existing], Existing),
    ] {
        assert_eq!(joined_state(parts.iter().copied()), bolt, "{parts:?}");
    }
    let sheet = plan(&marked, Paper::A3);
    let rows = list_rows(&sheet);
    let has = |row: &[&str]| {
        rows.iter()
            .any(|own| own.windows(row.len()).any(|own| own == row))
    };
    // Of 8 studs 4 are new, of the others nothing: their state stands where the pieces to be made would.
    for row in [
        &["12", "4"][..],
        &["Also 3 existing, 1 demolished"],
        &["11", "1 existing"],
        &["Also 1 demolished"],
        &["20", "2 existing"],
        &["21", "1 demolished"],
        &["22", "1 bought in"],
        &["13", "1"],
    ] {
        assert!(has(row), "{row:?} in {rows:?}");
    }
    assert_eq!(sheet.shortened_texts, 0);
    // 20 - 4 - 2 - 2 - 1 - 1 are new; 3 + 1 + 2 stay and 1 + 1 + 1 go.
    let texts: Vec<&str> = sheet.texts.iter().map(|own| own.content.as_str()).collect();
    assert!(texts.contains(&"10"), "{texts:?}");
    assert!(
        texts.contains(&"Also 6 existing, 3 demolished, 1 bought in"),
        "{texts:?}"
    );
}

/// 48 numbers, of each one new post and one old: two lines each, which no end of a column or page parts.
#[test]
fn a_line_of_old_parts_stays_with_its_row() {
    let many = (0..96).map(|i| {
        let x = f64::from(i) * 100.0;
        let (from, to) = (v(x, 0.0, 0.0), v(x + 50.0, 50.0, 1000.0));
        let mut post = beam((&(i / 2 + 1).to_string(), "Post"), from, to, DVec3::Z);
        if i % 2 == 1 {
            post.state = PartState::Existing;
        }
        post
    });
    let all = input(many.collect(), vec![PlanView::new(Direction::Front)]);
    for (paper, orientation) in [
        (Paper::A4, Orientation::Upright),
        (Paper::A4, Orientation::Landscape),
        (Paper::A3, Orientation::Landscape),
    ] {
        let how = SheetSettings {
            orientation,
            ..settings(paper)
        };
        let pages = plan_lists(&all, &how).unwrap();
        let mut count = 0;
        for page in &pages {
            assert_eq!(page.unlisted, 0);
            let of = |text: &'static str| page.texts.iter().filter(move |own| own.content == text);
            for below in of("Also 1 existing") {
                let mut names = of("Post").map(|own| own.at - below.at);
                assert!(names.any(|by| by.x.abs() < 0.1 && (by.y - 3.9).abs() < 0.1));
                count += 1;
            }
            assert_eq!(of("Post").count(), of("Also 1 existing").count());
        }
        assert_eq!(count, 48, "{paper:?} {orientation:?}");
    }
    // Beside the title block too, where the last line counts what has no room.
    let sheet = plan(&all, Paper::A4);
    let of = |text: &str| sheet.texts.iter().filter(|own| own.content == text).count();
    assert_eq!(of("Post"), of("Also 1 existing"));
    let rest = format!("+ {} more rows, see the part list", 48 - of("Post"));
    assert_eq!(of(&rest), 1, "{:?}", list_rows(&sheet));
}

#[test]
fn the_part_list_counts_equal_parts() {
    let view = || vec![PlanView::new(Direction::Front)];
    let mut parts = wall();
    // Numbers are ordered as numbers, not as letters.
    parts[0].part_number = "9".into();
    let sheet = plan(&input(parts, view()), Paper::A4);
    let rows = list_rows(&sheet);
    let head = ["No.", "Quantity", "Part", "Dimensions", "Material"];
    assert_eq!(rows[0], head);
    let short: Vec<&[&str]> = rows[1..].iter().map(|row| &row[..2]).collect();
    let expected = [
        ["9", "1"],
        ["11", "2"],
        ["12", "8"],
        ["13", "1"],
        ["14", "1"],
        ["15", "1"],
        ["16", "1"],
        ["20", "2"],
        ["21", "1"],
        ["22", "1"],
        ["23", "1"],
    ];
    assert_eq!(short, expected);
    // Section and length of a stud, extent and thickness of a sheet.
    assert_eq!(rows[3][2..], ["Stiel", "60 × 160 × 2520", "Fichte C24"]);
    assert_eq!(rows[8][2..], ["Beplankung", "625 × 2700 × 15", "OSB/3"]);

    // Beside the title block of an upright A4 are 190 - 138 = 52 mm, too little for the sizes: no row is shown there cut.
    let upright = SheetSettings {
        orientation: Orientation::Upright,
        ..settings(Paper::A4)
    };
    let narrow = input(wall(), view());
    let sheet = plan_sheet(&narrow, &upright).unwrap();
    assert_eq!(list_rows(&sheet), [["11 rows, see the part list"]]);
    assert_eq!((sheet.unlisted, sheet.shortened_texts), (11, 0));
    let pages = plan_lists(&narrow, &upright).unwrap();
    assert_eq!((pages.len(), pages[0].shortened_texts), (1, 0));
    assert_eq!(rows_of(&pages[0], |_| true)[0], head);

    // Too many rows: those that are shown and those that are counted make all 150.
    let many = (1..=150).map(|i| {
        let x = f64::from(i) * 100.0;
        let (from, to) = (v(x, 0.0, 0.0), v(x + 50.0, 50.0, 1000.0));
        beam((&i.to_string(), "Stab"), from, to, DVec3::Z)
    });
    let all = input(many.collect(), view());
    let sheet = plan(&all, Paper::A4);
    let rows = list_rows(&sheet);
    let last = rows[rows.len() - 1][0];
    let words: Vec<&str> = last.splitn(3, ' ').collect();
    assert_eq!(words[2], "more rows, see the part list");
    assert_eq!(rows.len() - 2 + words[1].parse::<usize>().unwrap(), 150);
    // On sheets of their own they are all there, once each.
    let pages = plan_lists(&all, &settings(Paper::A4)).unwrap();
    let mut numbers = Vec::new();
    for page in &pages {
        assert_eq!(page.unlisted, 0);
        let floor = strip(page);
        let rows = rows_of(page, |text| text.at.y > floor);
        // Two lists stand side by side.
        assert!(rows[0].chunks(5).all(|own| own == head));
        let rows = rows[1..].iter().flat_map(|row| row.chunks(5));
        numbers.extend(rows.map(|row| row[0].parse::<u32>().unwrap()));
    }
    assert!(pages.len() > 1);
    numbers.sort_unstable();
    assert_eq!(numbers, (1..=150).collect::<Vec<_>>());
}

/// The joist hangers of a trimmer stand beside it, and only a list with a remark has the column.
#[test]
fn the_part_list_has_the_remarks() {
    let mut parts = wall();
    let twin = parts
        .iter()
        .position(|part| part.part_number == "20")
        .unwrap();
    parts[twin].remark = "1 hanger 100 × 240".into();
    let sheet = plan(
        &input(parts, vec![PlanView::new(Direction::Front)]),
        Paper::A3,
    );
    let rows = list_rows(&sheet);
    assert_eq!(rows[0].last(), Some(&"Remark"));
    let own = rows.iter().filter(|row| row[0] == "20");
    let own: Vec<(&str, usize)> = own.map(|row| (row[1], row.len())).collect();
    // The other one of the same number has none and stands in a row of its own.
    assert_eq!(own, [("1", 5), ("1", 6)]);
    assert!(
        rows.iter()
            .any(|row| row.last() == Some(&"1 hanger 100 × 240"))
    );
}

/// A sling at the middle of every stud, where its number stands otherwise, 1320 up: the ring of 1.5 stays free.
#[test]
fn nothing_is_written_over_a_lifting_point() {
    let studs = [0.0, 595.0, 1250.0, 2440.0, 3095.0, 3720.0, 4345.0, 4940.0];
    let slings = (1..).zip(studs).map(|(count, x)| {
        let at = v(x + 30.0, 15.0, 1320.0);
        spot(at, &format!("{count}: 79 kg, pull 160 kg"), SpotKind::Sling)
    });
    let hung = PlanInput {
        spots: slings.collect(),
        ..input(wall(), vec![PlanView::new(Direction::Front)])
    };
    let sheet = plan(&hung, Paper::A3);
    let rings = sheet.lines.iter().filter(|line| line.points.len() == 25);
    let rings = rings.map(|line| around(line.points.iter().copied()));
    let rings = rings.filter(|(low, high)| (high.x - low.x - 3.0).abs() < 0.01);
    let rings: Vec<DVec2> = rings.map(|(low, high)| (low + high) / 2.0).collect();
    assert_eq!(rings.len(), studs.len());
    for text in &sheet.texts {
        let size = if text.upright {
            (DVec2::new(-text.height, 0.0), DVec2::new(0.0, text.width))
        } else {
            (DVec2::ZERO, DVec2::new(text.width, text.height))
        };
        let (low, high) = (text.at + size.0, text.at + size.1);
        let over = rings
            .iter()
            .find(|at| at.clamp(low, high).distance(**at) < 1.45);
        assert_eq!(over, None, "{}", text.content);
    }
    // Every number of a stud and every load is still there.
    let count = |own: &str| {
        sheet
            .texts
            .iter()
            .filter(|text| text.content.contains(own))
            .count()
    };
    assert_eq!(count("79 kg"), studs.len());
    assert_eq!(sheet.omitted, 0);

    // A block of 300 over a sill of 10 000, with a sling every 100 all around: at any scale for A4 the rings touch each
    // other, and there is no way from the block out between them. Its number is there all the same, at the same scale
    // as without slings, and no ring runs through a text.
    let around = (0..10).flat_map(|x| (0..5).map(move |z| (x, z)));
    let around = around.map(|(x, z)| {
        let at = v(
            4700.0 + f64::from(x) * 100.0,
            15.0,
            830.0 + f64::from(z) * 100.0,
        );
        spot(at, "", SpotKind::Sling)
    });
    let parts = || {
        let sill = (v(0.0, 0.0, 0.0), v(10_000.0, 60.0, 60.0));
        let block = (v(5000.0, 0.0, 1000.0), v(5300.0, 60.0, 1060.0));
        let sill = beam(("1", "Sill"), sill.0, sill.1, DVec3::X);
        vec![sill, beam(("7", "Block"), block.0, block.1, DVec3::X)]
    };
    let bare = input(parts(), vec![PlanView::new(Direction::Front)]);
    let full = PlanInput {
        spots: around.collect(),
        ..input(parts(), vec![PlanView::new(Direction::Front)])
    };
    let (bare, full) = (plan(&bare, Paper::A4), plan(&full, Paper::A4));
    let words = |sheet: &Sheet| {
        let texts = sheet.texts.iter().map(|text| text.content.clone());
        let texts = texts.filter(|text| *text != sheet.fingerprint);
        let mut texts: Vec<String> = texts.collect();
        texts.sort();
        texts
    };
    assert_eq!((full.scale, words(&full)), (bare.scale, words(&bare)));
    for text in full.texts.iter().filter(|text| !text.upright) {
        let (low, high) = (text.at, text.at + DVec2::new(text.width, text.height));
        let visible = full
            .lines
            .iter()
            .filter(|own| own.kind == LineKind::Visible);
        let mut points = visible.flat_map(|line| &line.points);
        let is_under = |at: &DVec2| at.cmpgt(low).all() && at.cmplt(high).all();
        assert!(!points.any(is_under), "{}", text.content);
    }
}

/// Firm and project stand in a second column on A3, which halves the width of the list. The rows come before that.
#[test]
fn a_long_part_list_keeps_its_rows_beside_a_full_title_block() {
    let many = (1..=50).map(|i| {
        let x = f64::from(i) * 100.0;
        let (from, to) = (v(x, 0.0, 0.0), v(x + 50.0, 50.0, 1000.0));
        beam((&i.to_string(), "Stab"), from, to, DVec3::Z)
    });
    let plan = input(many.collect(), vec![PlanView::new(Direction::Front)]);
    let empty = settings(Paper::A3);
    let mut full = empty.clone();
    full.firm.name = "Woodworm Ltd".into();
    full.data.client = "Family Example".into();
    full.data.site = "1 Example Lane".into();
    full.data.drawn_by = "A. Example".into();
    let [empty, full] = [empty, full].map(|settings| plan_sheet(&plan, &settings).unwrap());
    assert_eq!((empty.unlisted, full.unlisted), (0, 0));
    let is_there = |text: &str| full.texts.iter().any(|own| own.content == text);
    assert!(is_there("Woodworm Ltd") && is_there("Family Example"));
}

fn spot(at: DVec3, text: &str, kind: SpotKind) -> PlanSpot {
    PlanSpot {
        at,
        text: text.into(),
        kind,
    }
}

/// Two places 2000 apart, marked in both views and named in the first, and two remarks under the views, of which the
/// second is too long for one line and stands there to its last word. The second place is on the post between the
/// struts, so that its name lies on one of them wherever it goes: they are interrupted there.
#[test]
fn places_are_marked_and_remarks_stand_below() {
    let views = [Direction::Front, Direction::Top].map(PlanView::new);
    let words = (1..=90).map(|word| format!("{word}. word"));
    let long = words.collect::<Vec<_>>().join(" ");
    let hung = PlanInput {
        spots: vec![
            spot(
                v(2000.0, 0.0, 1000.0),
                "1: 79 kg, pull 160 kg",
                SpotKind::Sling,
            ),
            spot(
                v(4000.0, 0.0, 1000.0),
                "S 277 kg with both windows",
                SpotKind::Centre,
            ),
            // Counted along X. The other way leads into the first view and is seen from above.
            spot(
                v(500.0, 0.0, 1000.0),
                "0",
                SpotKind::Start(vec![DVec3::X, DVec3::Y]),
            ),
        ],
        remarks: vec!["No proof of strength.".into(), long.clone()],
        ..input(truss(), views.to_vec())
    };
    let sheet = plan(&hung, Paper::A3);
    for text in ["1: 79 kg, pull 160 kg", "S 277 kg with both windows"] {
        let mut named = sheet.texts.iter().filter(|own| own.content == text);
        let own = named.next().unwrap();
        assert!(named.next().is_none());
        let (low, high) = (own.at, own.at + DVec2::new(own.width, own.height));
        let is_in = |at: DVec2| at.cmpgt(low).all() && at.cmplt(high).all();
        for line in &sheet.lines {
            let mut pieces = line.points.windows(2);
            let is_clear = pieces.all(|own| {
                let mut steps = (0..=200).map(|step| own[0].lerp(own[1], f64::from(step) / 200.0));
                !steps.any(is_in)
            });
            assert!(is_clear, "{text}: {line:?}");
        }
    }
    let first = sheet
        .texts
        .iter()
        .position(|t| t.content == hung.remarks[0]);
    let remarks = &sheet.texts[first.unwrap()..];
    let said: Vec<&str> = remarks.iter().map(|own| own.content.as_str()).collect();
    assert_eq!(said[1..].join(" "), long);
    assert!(remarks.windows(2).all(|two| two[0].at.y > two[1].at.y));
    let is_inside = |own: &Text| own.at.y > strip(&sheet) && own.at.x + own.width < 410.0;
    assert!(remarks.iter().all(is_inside), "{remarks:?}");
    let circles = of_kind(&sheet, LineKind::Visible).into_iter();
    let circles = circles.filter(|line| line.len() > 3).map(|line| {
        let (low, high) = around(line.iter().copied());
        (low + high) / 2.0
    });
    let circles: Vec<DVec2> = circles.collect();
    assert_eq!(circles.len(), 4);
    for pair in circles.chunks(2) {
        assert!((pair[1] - pair[0]).distance(DVec2::X * 2000.0 / sheet.scale) < NEAR);
    }
    // A line across the beginning of each measure, 8 long, and an arrow of 7 the way it is counted.
    let mut counted: Vec<usize> = Vec::new();
    for pair in circles.chunks(2) {
        let start = pair[0] - DVec2::X * 1500.0 / sheet.scale;
        let is_measured = |way: &DVec2| {
            let has = |from: DVec2, to: DVec2| {
                let mut lines = sheet.lines.iter().map(|line| &line.points);
                lines.any(|own| {
                    own.len() == 2 && own[0].distance(from) < NEAR && own[1].distance(to) < NEAR
                })
            };
            let side = way.perp() * 4.0;
            has(start, start + *way * 7.0) && has(start - side, start + side)
        };
        counted.push(
            [DVec2::X, DVec2::Y]
                .iter()
                .filter(|way| is_measured(way))
                .count(),
        );
    }
    counted.sort_unstable();
    assert_eq!(counted, [1, 2]);
}

type Change = (&'static str, fn(&mut PlanInput));

#[test]
fn the_fingerprint_tells_a_changed_plan() {
    let view = section(Direction::Left, v(3000.0, 0.0, 0.0), None);
    let before = PlanInput {
        grid: vec![grid_line("A", DVec3::ZERO, DVec3::X)],
        zero: Some(0.0),
        ..input(truss(), vec![view])
    };
    let state = before.fingerprint();
    assert_eq!(plan(&before, Paper::A3).fingerprint, state);
    let after = |change: fn(&mut PlanInput)| {
        let mut other = before.clone();
        change(&mut other);
        other.fingerprint()
    };
    let same: [Change; 3] = [
        ("how to read it", |p| p.reading = Some("in m".into())),
        ("order", |p| p.parts.reverse()),
        ("mesh", |p| {
            Arc::make_mut(&mut p.parts[0].mesh).triangles.reverse();
        }),
    ];
    for (what, change) in same {
        assert_eq!(after(change), state, "{what}");
    }
    let other: [Change; 12] = [
        ("number", |p| p.parts[0].part_number.push('0')),
        ("place", |p| {
            let part = &mut p.parts[1];
            part.frame = part.frame.moved(DVec3::X * 0.1).unwrap();
        }),
        ("turned", |p| {
            let at = p.parts[1].frame.origin();
            p.parts[1].frame = Frame::new(at, DVec3::Z, DVec3::Y).unwrap();
        }),
        ("cut", |p| {
            p.parts[2].features.pop();
        }),
        ("part gone", |p| {
            p.parts.pop();
        }),
        ("depth", |p| {
            p.views[0].cut.as_mut().unwrap().depth = Some(9.0);
        }),
        ("direction", |p| p.views[0].direction = Direction::Top),
        ("hidden lines", |p| p.views[0].hidden = true),
        ("grid", |p| p.grid[0].name.push('1')),
        ("zero", |p| p.zero = Some(100.0)),
        ("marked", |p| {
            p.spots.push(spot(DVec3::ZERO, "S", SpotKind::Centre))
        }),
        ("remark", |p| p.remarks.push("4 slings".into())),
    ];
    for (what, change) in other {
        assert_ne!(after(change), state, "{what}");
    }
}

#[test]
fn broken_plans_are_refused() {
    let whole = PlanInput {
        grid: vec![grid_line("A", DVec3::ZERO, DVec3::X)],
        ..input(truss(), vec![PlanView::new(Direction::Front)])
    };
    let bad = |what| DrawingError::BadPlan(what);
    let bad_part = |what| DrawingError::BadValue {
        part: "Zerrbalken".into(),
        what,
    };
    fn free(plan: &mut PlanInput, toward: DVec3) {
        let up = DVec3::Z;
        plan.views[0].direction = Direction::Free { toward, up };
    }
    let cases: Vec<(Change, DrawingError)> = vec![
        (("no part", |p| p.parts.clear()), bad("parts")),
        (("no view", |p| p.views.clear()), bad("views")),
        (
            ("too many views", |p| {
                p.views = vec![p.views[0].clone(); MAX_VIEWS + 1];
            }),
            DrawingError::Limit("views"),
        ),
        (
            ("too many grid lines", |p| {
                p.grid = vec![p.grid[0].clone(); MAX_GRID + 1];
            }),
            DrawingError::Limit("grid lines"),
        ),
        (("no direction", |p| free(p, DVec3::ZERO)), bad("direction")),
        (("not a number", |p| free(p, DVec3::NAN)), bad("direction")),
        (
            ("up towards the viewer", |p| free(p, DVec3::Z)),
            bad("direction"),
        ),
        (
            ("cut seen from behind", |p| {
                p.views[0].cut = section(Direction::Back, DVec3::ZERO, None).cut;
            }),
            bad("cut"),
        ),
        (
            ("depth", |p| {
                p.views[0] = section(Direction::Front, v(0.0, 80.0, 0.0), Some(f64::NAN));
            }),
            bad("cut"),
        ),
        // The truss begins 500 behind the cut.
        (
            ("nothing to see", |p| {
                p.views[0] = section(Direction::Front, v(0.0, -500.0, 0.0), Some(10.0));
            }),
            DrawingError::EmptyView("Section A–A".into()),
        ),
        (
            ("zero", |p| p.zero = Some(f64::INFINITY)),
            bad("zero height"),
        ),
        (("weight", |p| p.weight = Some(-1.0)), bad("weight")),
        (
            ("blank", |p| {
                p.parts[0].blank = Blank::Round {
                    length: 0.0,
                    diameter: 9.0,
                };
            }),
            bad_part("blank"),
        ),
        (
            ("mesh", |p| p.parts[0].mesh = Arc::default()),
            bad_part("mesh"),
        ),
        (
            ("feature", |p| {
                p.parts[0].features = vec![Feature::Bore {
                    point: DVec3::NAN,
                    direction: DVec3::Y,
                    diameter: 10.0,
                    depth: None,
                }];
            }),
            bad_part("feature"),
        ),
    ];
    for ((what, change), error) in cases {
        let mut broken = whole.clone();
        change(&mut broken);
        let result = plan_sheet(&broken, &settings(Paper::A3));
        assert_eq!(result, Err(error), "{what}");
    }
}

#[test]
fn hostile_texts_stay_in_their_places() {
    let nasty = "</text><script>&\"%%c\\P\r\n  0\r\nEOF\u{0}ü漢".repeat(500);
    let mut parts = truss();
    for part in &mut parts {
        part.part_number = nasty.clone();
        part.name = nasty.clone();
        part.material = nasty.clone();
        part.group = nasty.clone();
    }
    let view = PlanView {
        name: nasty.clone(),
        ..section(Direction::Front, v(0.0, 80.0, 0.0), None)
    };
    let input = PlanInput {
        number: nasty.clone(),
        name: nasty.clone(),
        comment: nasty.clone(),
        grid: vec![grid_line(&nasty, v(4000.0, 0.0, 0.0), DVec3::X)],
        ..input(parts, vec![view])
    };
    let sheet = plan(&input, Paper::A3);
    check_texts(&sheet, Paper::A3.size(), "nasty");
    let svg = to_svg(&sheet);
    assert!(!svg.contains("<script") && !svg.contains('\u{0}'));
    assert!(to_pdf(&[sheet]).is_ok());
}

/// At 1:25 the area is 72 by 5 on the paper: room for one line, and the name alone is longer than a line may be.
#[test]
fn a_long_first_line_leaves_the_last_one_on_the_sheet() {
    let board = beam(
        ("1", "Board"),
        v(0.0, 0.0, 0.0),
        v(8000.0, 5000.0, 100.0),
        DVec3::X,
    );
    let corners = [
        (2000.0, 1000.0),
        (3800.0, 1000.0),
        (3800.0, 1125.0),
        (2000.0, 1125.0),
    ];
    let name = "Hauswirtschaftsraum mit Heizung, Waschmaschine und Trockner";
    let note = Note {
        lines: vec![name.into(), "0.23 m²".into()],
        places: vec![(v(2900.0, 1062.5, 100.0), DVec3::Y)],
        within: vec![corners.map(|(x, y)| v(x, y, 100.0)).to_vec()],
        ..Note::default()
    };
    let view = PlanView {
        numbers: false,
        dimensions: Dimensions::None,
        notes: vec![note],
        ..PlanView::new(Direction::Top)
    };
    let sheet = single(vec![board], view, Paper::A3);
    assert_eq!(sheet.scale.to_bits(), 25.0_f64.to_bits());
    let texts = texts(&sheet, false);
    let is_whole =
        |text: &&str| text.starts_with("Hauswirtschaftsraum") && text.ends_with("0.23 m²");
    assert!(texts.iter().any(is_whole), "{texts:?}");
}

/// The pitch of a roof over a window: the lines of the window are 72 long at 1:25, and the place it is wanted at lies on
/// the upper one. There is room for 80 over it.
#[test]
fn a_word_stands_well_off_the_lines_where_there_is_room() {
    let board = beam(
        ("1", "Board"),
        v(0.0, 0.0, 0.0),
        v(8000.0, 5000.0, 100.0),
        DVec3::X,
    );
    let ring = [(2000.0, 2000.0), (3800.0, 2000.0), (3800.0, 4000.0)];
    let ring = ring.into_iter().chain([(2000.0, 4000.0)]);
    let note = Note {
        lines: vec!["DN 42°".into()],
        places: vec![(v(2900.0, 2010.0, 100.0), DVec3::Z)],
        within: vec![ring.map(|(x, y)| v(x, y, 100.0)).collect()],
        well_off: true,
        ..Note::default()
    };
    let edge = Drawn {
        kind: DrawnKind::Edge,
        points: vec![v(2000.0, 2000.0, 100.0), v(3800.0, 2000.0, 100.0)],
    };
    let view = PlanView {
        numbers: false,
        dimensions: Dimensions::None,
        notes: vec![note],
        drawn: vec![edge],
        ..PlanView::new(Direction::Top)
    };
    let sheet = single(vec![board], view, Paper::A3);
    assert_eq!(sheet.scale.to_bits(), 25.0_f64.to_bits());
    let word = sheet.texts.iter().find(|text| text.content == "DN 42°");
    let (low, _) = word.unwrap().bounds();
    let mut lines = sheet.lines.iter();
    let line = lines.find(
        |line| matches!(line.points.as_slice(), [a, b] if (a.distance(*b) - 72.0).abs() < 1e-6),
    );
    let off = low.y - line.unwrap().points[0].y;
    assert!((2.0..5.0).contains(&off), "{off}");
}

#[test]
fn equal_distances_are_one_value_where_asked_and_only_measured_parts_give_places() {
    // Six posts of 100 mm at 500 mm: their axes lie at 50, 550, ... 2550, five distances of 500.
    let posts = || -> Vec<PlanPart> {
        (0..6)
            .map(|i| {
                let x = 500.0 * f64::from(i);
                beam(
                    ("1", "Post"),
                    v(x, 0.0, 0.0),
                    v(x + 100.0, 100.0, 2000.0),
                    DVec3::Z,
                )
            })
            .collect()
    };
    let view = |equal_runs, measured| PlanView {
        equal_runs,
        measured,
        ..PlanView::new(Direction::Front)
    };
    let all = single(posts(), view(false, None), Paper::A3);
    assert!(texts(&all, false).contains(&"1050"));
    let grouped = single(posts(), view(true, None), Paper::A3);
    let text = texts(&grouped, false);
    // The row is `5 × 500` along the line; its ends keep their running values 50 and 2550, which
    // are positions, so no sum stands where a position is expected.
    assert!(text.contains(&"5 × 500"), "{text:?}");
    assert!(!text.iter().any(|t| t.contains('=')), "{text:?}");
    assert!(
        !text.contains(&"1050") && !text.contains(&"1550"),
        "{text:?}"
    );
    // Position: the marks of the ends lie about 2500 / scale apart, the row text between them.
    let middle = |content: &str| {
        let found = grouped.texts.iter().find(|t| t.content == content).unwrap();
        let (low, high) = found.bounds();
        (low.x + high.x) / 2.0
    };
    let (first, last) = (middle("50"), middle("2550"));
    assert!(
        (last - first - 2500.0 / grouped.scale).abs() < 4.0, // texts may shift by up to 2 mm each
        "{first} {last}"
    );
    assert!((middle("5 × 500") - (first + last) / 2.0).abs() < 4.0);
    // A post out of the grid breaks the row; both rows are written. Axes: 50 ... 2550, 3070, then
    // 3550, 4050, 4550, 5050: five distances of 500 and three of 500, with 520 and 480 between.
    let xs = [0.0, 500.0, 1000.0, 1500.0, 2000.0, 2500.0, 3020.0];
    let more = xs.into_iter().chain([3500.0, 4000.0, 4500.0, 5000.0]);
    let broken: Vec<PlanPart> = more
        .map(|x| {
            beam(
                ("1", "Post"),
                v(x, 0.0, 0.0),
                v(x + 100.0, 100.0, 2000.0),
                DVec3::Z,
            )
        })
        .collect();
    let two_rows = single(broken, view(true, None), Paper::A2);
    let text = texts(&two_rows, false);
    assert!(
        text.contains(&"5 × 500") && text.contains(&"3 × 500"),
        "{text:?}"
    );
    assert!(text.contains(&"3070"), "{text:?}");
    // Only the first two posts give places: 50 and 550, and no run.
    let two = single(posts(), view(true, Some(vec![0, 1])), Paper::A3);
    let text = texts(&two, false);
    assert!(text.contains(&"550") && !text.contains(&"1050"), "{text:?}");
    assert!(!text.iter().any(|t| t.contains('×')), "{text:?}");
}

#[test]
fn marks_write_runs_of_equal_distances_and_the_heights_from_zero() {
    // Six posts of 100 mm at 500 mm, 2000 mm high; their axes lie at 50, 550, ... 2550.
    let posts: Vec<PlanPart> = (0..6)
        .map(|i| {
            let x = 500.0 * f64::from(i);
            beam(
                ("1", "Post"),
                v(x, 0.0, 0.0),
                v(x + 100.0, 100.0, 2000.0),
                DVec3::Z,
            )
        })
        .collect();
    let marks = Marks {
        // Five distances of 500: one run, 5 × 500 = 2500.
        below: (0..6).map(|i| 50.0 + 500.0 * f64::from(i)).collect(),
        // 100, 400, 700, 1000: three distances of 300, the first of them at the rest of 100.
        above: vec![100.0, 400.0, 700.0, 1000.0],
        // Heights from the floor: 900 and 2000 (only one value each, no running 1100).
        beside: vec![900.0, 2000.0],
        beside_running: true,
        ..Marks::default()
    };
    let view = PlanView {
        marks: Some(marks),
        dimensions: Dimensions::Overall,
        ..PlanView::new(Direction::Front)
    };
    let sheet = single(posts, view, Paper::A3);
    let text = texts(&sheet, false);
    assert_eq!(sheet.omitted, 0, "{text:?}");
    assert!(text.contains(&"5 × 500 = 2500"), "{text:?}");
    assert!(text.contains(&"3 × 300 = 900"), "{text:?}");
    assert!(text.contains(&"900") && text.contains(&"2000"), "{text:?}");
    assert!(!text.contains(&"1100"), "{text:?}");
}

/// The gaps around a window: 15, 30 and 20 are shorter on the paper than their figures, at the ends of the line and
/// within it.
#[test]
fn no_length_of_a_chain_runs_through_the_figure_of_another() {
    let board = beam(
        ("1", "Board"),
        v(0.0, 0.0, 0.0),
        v(1200.0, 100.0, 1200.0),
        DVec3::Z,
    );
    let marks = Marks {
        below: vec![0.0, 15.0, 1185.0, 1200.0],
        beside: vec![0.0, 30.0, 600.0, 620.0, 1200.0],
        ..Marks::default()
    };
    let view = PlanView {
        marks: Some(marks),
        dimensions: Dimensions::None,
        ..PlanView::new(Direction::Front)
    };
    let sheet = single(vec![board], view, Paper::A3);
    check_texts(&sheet, Paper::A3.size(), "gaps");
    let is_figure = |text: &&Text| text.content.parse::<u32>().is_ok() && !text.bold;
    let floor = strip(&sheet);
    let figures = sheet.texts.iter().filter(|text| text.at.y > floor);
    let figures: Vec<&Text> = figures.filter(is_figure).collect();
    let values = figures.iter().map(|text| text.content.as_str()).collect();
    let expected = ["1170", "15", "15", "20", "30", "570", "580"];
    assert_eq!(sorted(values), expected);
    let lines = of_kind(&sheet, LineKind::Dimension);
    for length in [15.0, 1170.0, 30.0, 570.0, 20.0, 580.0] {
        let is_it =
            |line: &&[DVec2]| (line[0].distance(line[1]) * sheet.scale - length).abs() < NEAR;
        assert!(lines.iter().any(is_it), "{length} has no line");
    }
    for line in lines {
        for text in &figures {
            let (low, high) = text.bounds();
            let is_crossed = |p: &[DVec2]| crosses(p[0], p[1], low, high);
            assert!(
                !line.windows(2).any(is_crossed),
                "{} is crossed",
                text.content
            );
        }
    }
}

/// Beside a round hole at an edge a kernel's mesh reaches a little over the solid. No size may show that, neither where
/// the blank ends nor where a slanting cut does.
/// A board before a higher one, both 60 thick and 2000 long and bored together, with a bolt in the right-hand hole.
fn bored_boards() -> Vec<PlanPart> {
    let board = |number, y, height, holes: &[DVec2]| {
        let outline = rectangle(DVec2::ZERO, DVec2::new(2000.0, height));
        let frame = Frame::new(v(0.0, y, 0.0), DVec3::X, DVec3::Y).unwrap();
        let through: Vec<(DVec2, f64)> = holes.iter().map(|at| (*at, 14.0)).collect();
        let mut part = timber((number, "Board"), frame, &outline, 60.0, &through);
        let bores = holes.iter().map(|at| bore(*at, 14.0, None, DVec3::Y));
        part.features.extend(bores);
        part
    };
    let (left, right) = (DVec2::new(300.0, 100.0), DVec2::new(1700.0, 100.0));
    let mut front = board("1", 0.0, 200.0, &[left, right]);
    front.features.extend([
        // For a washer, from the front.
        bore(left, 50.0, Some(20.0), DVec3::Y),
        // From behind.
        bore(DVec2::new(600.0, 50.0), 20.0, Some(40.0), DVec3::NEG_Y),
    ]);
    let others = [DVec2::new(900.0, 110.0), DVec2::new(1000.0, 300.0)];
    let back = board("2", 60.0, 400.0, &[left, right, others[0], others[1]]);
    let bolt = beam(
        ("", "Bolt"),
        v(1690.0, -10.0, 90.0),
        v(1710.0, 130.0, 110.0),
        DVec3::Y,
    );
    vec![front, back, bolt]
}

/// A hole in a board 60 thick.
fn bore(at: DVec2, diameter: f64, depth: Option<f64>, direction: DVec3) -> Feature {
    let y = if direction.y > 0.0 { 0.0 } else { 60.0 };
    Feature::Bore {
        point: v(at.x, y, at.y),
        direction,
        diameter,
        depth,
    }
}

#[test]
fn bores_that_one_sees_have_places_a_cross_and_a_count() {
    let front = || PlanView::new(Direction::Front);
    // The hole of the higher board at 900, 110 is hidden behind the lower one, and the one from behind is not open.
    let seen = [
        vec![300.0, 1000.0, 1700.0, 2000.0],
        vec![100.0, 200.0, 300.0, 400.0],
    ];
    // From behind the higher board shows all of its holes and hides the lower one.
    let behind = [
        vec![300.0, 1000.0, 1100.0, 1700.0, 2000.0],
        vec![100.0, 110.0, 300.0, 400.0],
    ];
    // 30 deep in the lower board the one for the washer is gone and the one from behind is open.
    let opened = [
        vec![300.0, 600.0, 1000.0, 1700.0, 2000.0],
        vec![50.0, 100.0, 200.0, 300.0, 400.0],
    ];
    let beside = [
        vec![696.0, 1396.0, 1696.0],
        vec![100.0, 200.0, 300.0, 400.0],
    ];
    let boxed = |at: DVec3, normal: DVec3| PlanView {
        bounds: vec![Plane::new(at, normal).unwrap()],
        ..front()
    };
    let cases = [
        (front(), seen, vec!["1× Ø50/14", "2× Ø14"], 3),
        (PlanView::new(Direction::Back), behind, vec!["4× Ø14"], 4),
        // The box begins 4 beside the middle of the holes at 300, whose rim reaches into it.
        (
            boxed(v(304.0, 0.0, 0.0), DVec3::NEG_X),
            beside,
            vec!["2× Ø14"],
            2,
        ),
        // Its front opens the boards like the cut below.
        (
            boxed(v(0.0, 30.0, 0.0), DVec3::NEG_Y),
            opened.clone(),
            vec!["1× Ø20", "3× Ø14"],
            4,
        ),
        (
            section(Direction::Front, v(0.0, 30.0, 0.0), None),
            opened,
            vec!["1× Ø20", "3× Ø14"],
            4,
        ),
    ];
    for (view, places, labels, count) in cases {
        let what = format!("{:?} {:?}", view.direction, view.cut);
        let boards = Some(vec![0, 1]);
        let view = PlanView {
            measured: boards.clone(),
            ..view
        };
        let bored = PlanView {
            bores: boards,
            ..view.clone()
        };
        let sheet = single(bored_boards(), bored, Paper::A3);
        assert_eq!(ticks(&sheet), places, "{what}");
        let said = texts(&sheet, false);
        let said: Vec<&str> = said.into_iter().filter(|text| text.contains('Ø')).collect();
        assert_eq!((said, sheet.omitted), (labels, 0), "{what}");
        assert_eq!(of_kind(&sheet, LineKind::Centre).len(), 2 * count, "{what}");
        // Without the wish the sheet stays as it was.
        let plain = single(bored_boards(), view, Paper::A3);
        assert!(of_kind(&plain, LineKind::Centre).is_empty(), "{what}");
        assert_ne!(plain.fingerprint, sheet.fingerprint, "{what}");
    }
}

/// The caller measures a place at 500 along and one at 400 up; the holes are at 300, 1000 and 1700, 100 and 300 high.
#[test]
fn bores_stand_in_the_chains_that_the_caller_chose() {
    let view = PlanView {
        bores: Some(vec![0, 1]),
        marks: Some(Marks {
            below: vec![500.0],
            beside: vec![400.0],
            beside_running: true,
            ..Marks::default()
        }),
        ..PlanView::new(Direction::Front)
    };
    let sheet = single(bored_boards(), view, Paper::A3);
    let places = [
        vec![0.0, 300.0, 500.0, 1000.0, 1700.0, 2000.0],
        vec![100.0, 300.0, 400.0],
    ];
    assert_eq!(ticks(&sheet), places);
    assert!(texts(&sheet, false).contains(&"2× Ø14"));
}

/// The board from 0 to 500 lies across the post from 100 to 200, see `board_and_post`. The box goes from -50 to 150
/// along, from 10 to 100 back and from 480 to 900 up. Of the board 150 by 20 by 70 are in it, of the post 50 by 50 by 420,
/// which begins behind the front of the box.
#[test]
fn a_box_leaves_what_lies_in_it_cut_at_its_sides() {
    let plane = |at: DVec3, normal: DVec3| Plane::new(at, normal).unwrap();
    let front = plane(v(0.0, 10.0, 0.0), DVec3::NEG_Y);
    let right = plane(v(150.0, 0.0, 0.0), DVec3::X);
    let others = [
        plane(v(0.0, 100.0, 0.0), DVec3::Y),
        plane(v(-50.0, 0.0, 0.0), DVec3::NEG_X),
        plane(v(0.0, 0.0, 900.0), DVec3::Z),
        plane(v(0.0, 0.0, 480.0), DVec3::NEG_Z),
    ];
    let view = |direction, cut: Plane, other: Plane| {
        let mut view = section(direction, cut.origin(), None);
        view.cut = view.cut.map(|own| Section { plane: cut, ..own });
        view.bounds = others.into_iter().chain([other]).collect();
        view.dimensions = Dimensions::None;
        view
    };
    let askew = Direction::Free {
        toward: v(1.0, -1.0, 0.0),
        up: DVec3::Z,
    };
    let half = std::f64::consts::FRAC_1_SQRT_2;
    // The outlines of the cut faces: the board at the front 150 by 70; at the right the board 20 by 70 and the post 50
    // by 420. Seen askew they are all there, level lengths by the cosine of 45 degrees.
    let cases = [
        (view(Direction::Front, front, right), [150.0, 420.0], 440.0),
        (view(Direction::Right, right, front), [90.0, 420.0], 1120.0),
        (
            view(askew, front, right),
            [(150.0 + 90.0) * half, 420.0],
            980.0 + 140.0 + 440.0 * half,
        ),
    ];
    for (view, size, outlines) in cases {
        let what = format!("{:?}", view.direction);
        let keeps = |part: &PlanPart| view.keeps_part(part).unwrap();
        assert_eq!(
            board_and_post().iter().map(keeps).collect::<Vec<_>>(),
            [true, true, false],
            "{what}"
        );
        let sheet = single(board_and_post(), view, Paper::A4);
        let (low, high) = picture(&sheet);
        let found = (high - low) * sheet.scale;
        assert!(
            (found - DVec2::from(size)).length() < 1e-3,
            "{what} {found}"
        );
        let cut = length(&sheet, LineKind::Cut);
        assert!((cut - outlines).abs() < 1e-3, "{what} {cut}");
    }
    // It runs along x + z = 1250 past the corner of the box at 150 and 900, though it reaches over all of its sides.
    let slope = Frame::new(v(-500.0, 20.0, 1750.0), v(1.0, 0.0, -1.0), DVec3::Y).unwrap();
    let past = rectangle(DVec2::ZERO, DVec2::new(2000.0, 60.0));
    let past = timber(("4", "Past"), slope, &past, 60.0, &[]);
    assert!(
        !view(Direction::Front, front, right)
            .keeps_part(&past)
            .unwrap()
    );
}

/// A panel with corners at the top, and a gable with an opening from 1000 to 1300 along and from 1200 to 1500 up. Places
/// count from the lower left corner of what the box leaves.
#[test]
fn a_box_leaves_no_dimensions_to_corners_beside_it() {
    let p = DVec2::new;
    let panel = [
        p(0.0, 0.0),
        p(2000.0, 0.0),
        p(2000.0, 1000.0),
        p(1700.0, 1400.0),
        p(1000.0, 1600.0),
        p(300.0, 1400.0),
        p(0.0, 1000.0),
    ];
    let panel = sheet(("1", "Panel"), &panel, 0.0, 20.0);
    let outline = vec![
        p(0.0, 0.0),
        p(4000.0, 0.0),
        p(4000.0, 1000.0),
        p(2600.0, 2500.0),
        p(0.0, 1000.0),
    ];
    let hole = rectangle(p(1000.0, 1200.0), p(1300.0, 1500.0));
    let mesh = prism(
        &outline,
        &[Hole::new(hole.clone())],
        |p| p.extend(0.0),
        DVec3::Z * 20.0,
    );
    let gable = PlanPart {
        blank: Blank::Panel {
            outline: Region::new(outline.clone(), vec![hole]).unwrap(),
            thickness: 20.0,
        },
        mesh: Arc::new(mesh),
        ..sheet(("2", "Gable"), &outline, 0.0, 20.0)
    };
    let opening = [500.0, 800.0, 3000.0];
    type Row<'a> = (&'a PlanPart, [f64; 4], [&'a str; 2], &'a [f64], &'a [f64]);
    // Left, right, bottom and top of the box, width and height of what is left, then the places below and at the left.
    let cases: [Row<'_>; 7] = [
        (
            &panel,
            [900.0, 1900.0, -100.0, 600.0],
            ["1000", "600"],
            &[],
            &[],
        ),
        (
            &gable,
            [500.0, 3500.0, -50.0, 800.0],
            ["3000", "800"],
            &[],
            &[],
        ),
        // The lower corners of the opening are left.
        (
            &gable,
            [500.0, 3500.0, -50.0, 1300.0],
            ["3000", "1300"],
            &opening,
            &[1200.0, 1300.0],
        ),
        // No corner of it is left, but a piece of its sides.
        (
            &gable,
            [500.0, 3500.0, 1250.0, 1450.0],
            ["3000", "200"],
            &opening,
            &[],
        ),
        // All of it: the ridge at 2600, 2500 has its place again.
        (
            &gable,
            [-50.0, 4050.0, -50.0, 2550.0],
            ["4000", "2500"],
            &[1000.0, 1300.0, 2600.0, 4000.0],
            &[1000.0, 1200.0, 1500.0, 2500.0],
        ),
        // The same in a box that fits exactly.
        (
            &gable,
            [0.0, 4000.0, 0.0, 2500.0],
            ["4000", "2500"],
            &[1000.0, 1300.0, 2600.0, 4000.0],
            &[1000.0, 1200.0, 1500.0, 2500.0],
        ),
        // The opening begins where the box ends.
        (
            &gable,
            [500.0, 3500.0, -50.0, 1200.0],
            ["3000", "1200"],
            &[],
            &[],
        ),
    ];
    for (part, [left, right, bottom, top], size, below, beside) in cases {
        let sides = [
            (v(left, 0.0, 0.0), DVec3::NEG_X),
            (v(right, 0.0, 0.0), DVec3::X),
            (v(0.0, 0.0, bottom), DVec3::NEG_Z),
            (v(0.0, 0.0, top), DVec3::Z),
        ];
        let sides = sides.map(|(at, normal)| Plane::new(at, normal).unwrap());
        let view = PlanView {
            bounds: sides.to_vec(),
            ..PlanView::new(Direction::Front)
        };
        let drawn = single(vec![part.clone()], view, Paper::A3);
        assert_eq!(ticks(&drawn), [below, beside], "{left} {top}");
        let said = texts(&drawn, false);
        assert!(size.iter().all(|size| said.contains(size)), "{said:?}");
    }
}

#[test]
fn a_mesh_that_strays_from_the_solid_changes_no_size() {
    let strayed = |by: f64| -> Vec<PlanPart> {
        let mut parts = truss();
        for part in &mut parts {
            let mesh = Arc::make_mut(&mut part.mesh);
            let bounds = mesh.bounds().unwrap();
            let middle = bounds.centre();
            for axis in [DVec3::X, DVec3::Y, DVec3::Z] {
                let half = axis * (bounds.size().dot(axis) / 2.0 + by);
                mesh.positions.extend([middle - half, middle + half]);
                mesh.normals.extend([axis; 2]);
            }
        }
        parts
    };
    let drawn = |by: f64| {
        let views = [Direction::Front, Direction::Right].map(PlanView::new);
        let mut input = input(strayed(by), views.to_vec());
        for view in &mut input.views {
            view.dimensions = Dimensions::Faces;
        }
        let sheet = plan(&input, Paper::A2);
        let part = &input.parts[2];
        let row = solid::row(
            "Sparren",
            "3",
            part.blank.clone(),
            (*part.mesh).clone(),
            part.features.clone(),
        );
        let own = part_sheet(&row, &settings(Paper::A3)).unwrap();
        let read = |sheet: &Sheet| -> Vec<String> {
            let mut all: Vec<String> = sheet.texts.iter().map(|t| t.content.clone()).collect();
            all.retain(|text| *text != sheet.fingerprint);
            all.sort_unstable();
            all
        };
        (read(&sheet), read(&own))
    };
    assert_eq!(drawn(0.09), drawn(0.0));
}

/// A size stands over its own length and not over the next one, where it would be read as that. At 1:50 the length of 500
/// is 10 mm long, and the chain that crosses it in its middle leaves too little room on either side: it gives way.
#[test]
fn a_size_stands_at_its_own_length_even_where_another_chain_crosses() {
    let beams = [0.0, 3000.0].map(|y| {
        beam(
            ("Balken", "1"),
            v(0.0, y, 0.0),
            v(4000.0, y + 100.0, 200.0),
            DVec3::X,
        )
    });
    let mut view = PlanView::new(Direction::Top);
    view.dimensions = Dimensions::None;
    let chain = |upright: bool, at: f64, places: &[f64]| InnerChain {
        key: String::new(),
        upright,
        at,
        off: 0.0,
        places: places.to_vec(),
        lengths: Vec::new(),
    };
    view.marks = Some(Marks {
        inside: vec![
            chain(false, 1500.0, &[0.0, 1000.0, 1250.0, 1750.0, 4000.0]),
            chain(true, 1500.0, &[200.0, 2800.0]),
        ],
        ..Marks::default()
    });
    let mut input = input(beams.to_vec(), vec![view]);
    input.largest_scale = Some(50.0);
    let sheet = plan(&input, Paper::A3);
    assert_eq!((sheet.scale, sheet.omitted), (50.0, 0));
    let lines = of_kind(&sheet, LineKind::Dimension);
    for (value, long) in [("1000", 20.0), ("250", 5.0), ("500", 10.0), ("2250", 45.0)] {
        let text = sheet.texts.iter().find(|text| text.content == value);
        let (low, high) = text.unwrap().bounds();
        let own = lines.iter().find(|line| {
            let way = line[line.len() - 1] - line[0];
            way.y.abs() < NEAR && (way.x - long).abs() < NEAR
        });
        let own = own.unwrap();
        let middle = low.midpoint(high).x;
        assert!(own[0].x < middle && middle < own[1].x, "{value}");
        let crossed = lines.iter().any(|line| {
            let (a, b) = (line[0], line[line.len() - 1]);
            a.min(b).cmplt(high).all() && a.max(b).cmpgt(low).all()
        });
        assert!(!crossed, "{value}");
    }

    // Edges every 2 mm over and under the length of 800 leave no room there. The next lengths have some, but there it would
    // be read as theirs: it goes out with a line from the middle of its own.
    let mut view = PlanView::new(Direction::Top);
    view.dimensions = Dimensions::None;
    view.marks = Some(Marks {
        inside: vec![chain(false, 1500.0, &[0.0, 1100.0, 1900.0, 4000.0])],
        ..Marks::default()
    });
    let edges = (0..9).map(|step| 1100.0 + 100.0 * f64::from(step));
    let edges = edges.map(|x| Drawn {
        kind: DrawnKind::Edge,
        points: vec![v(x, 1000.0, 200.0), v(x, 2000.0, 200.0)],
    });
    view.drawn = edges.collect();
    let mut input = PlanInput {
        largest_scale: Some(50.0),
        ..input.clone()
    };
    input.views = vec![view];
    let sheet = plan(&input, Paper::A3);
    assert_eq!((sheet.scale, sheet.omitted), (50.0, 0));
    let text = sheet.texts.iter().find(|text| text.content == "800");
    let (low, high) = text.unwrap().bounds();
    let lines = of_kind(&sheet, LineKind::Dimension);
    let is_long = |line: &&&[DVec2]| (line[line.len() - 1].x - line[0].x - 16.0).abs() < NEAR;
    let own = lines.iter().find(is_long).unwrap();
    let middle = own[0].midpoint(own[own.len() - 1]);
    let is_led = |line: &&[DVec2]| {
        let end = line[line.len() - 1];
        line[0].distance(middle) < NEAR && end.distance(end.clamp(low, high)) < 1.0
    };
    assert!(lines.iter().any(is_led), "{low} {high} {middle}");
    assert!((low.midpoint(high).y - middle.y).abs() > 5.0);
}

#[test]
fn the_arrow_points_to_the_north_of_the_plan() {
    for north in [DVec3::Y, v(3.0, -4.0, 0.0)] {
        let view = PlanView {
            north: Some(north),
            dimensions: Dimensions::None,
            numbers: false,
            ..PlanView::new(Direction::Top)
        };
        let sheet = single(truss(), view, Paper::A3);
        let arrow = sheet
            .fills
            .iter()
            .find(|fill| fill.points.len() == 3)
            .unwrap();
        let arrow = &arrow.points;
        let back = (arrow[1] + arrow[2]) / 2.0;
        let letter = sheet.texts.iter().find(|text| text.content == "N").unwrap();
        // The letter stands before the tip, by its middle.
        let middle = letter.at + DVec2::Y * letter.height / 2.0;
        let way = north.truncate().normalize();
        assert!(
            ((arrow[0] - back).normalize() - way).length() < 1e-6,
            "{north}"
        );
        assert!((middle - arrow[0]).dot(way) > 1.0, "{north}");
    }
}

#[test]
fn a_finished_front_is_one_surface_with_heights_pitch_and_letters_of_one_size() {
    // Two boards of 1000 × 2000 side by side in one plane, and one that stands 40 back beside them. Of the seven lines up
    // the front the joint at 1000 goes; the step at 2000 stays.
    let board = |x: f64, y: f64| {
        beam(
            ("", "Tafel"),
            v(x, y, 0.0),
            v(x + 1000.0, y + 20.0, 2000.0),
            DVec3::Z,
        )
    };
    let boards = || vec![board(0.0, 0.0), board(1000.0, 0.0), board(2000.0, 40.0)];
    let mark = |at: f64, text: &str| HeightMark {
        at,
        text: text.into(),
        keys: Vec::new(),
    };
    let view = |flush: bool| PlanView {
        name: "South".into(),
        dimensions: Dimensions::None,
        numbers: false,
        flush,
        heights: vec![
            mark(2000.0, "+2.00 top"),
            mark(0.0, "±0.00 floor"),
            mark(2010.0, "+2.01 edge"),
            mark(1990.0, "+1.99 rim"),
        ],
        ground: Some(-300.0),
        // Rises by 1000 over 1000.
        pitches: vec![Pitch {
            radians: std::f64::consts::FRAC_PI_4,
            ends: [v(0.0, 0.0, 2000.0), v(1000.0, 0.0, 3000.0)],
            keys: Vec::new(),
        }],
        ..PlanView::new(Direction::Front)
    };
    let drawn = |flush: bool| {
        let input = PlanInput {
            text: Some(2.0),
            without_list: true,
            ..input(boards(), vec![view(flush)])
        };
        plan(&input, Paper::A4)
    };
    let (sheet, open) = (drawn(true), drawn(false));
    check_texts(&sheet, Paper::A4.size(), "front");
    assert_eq!((sheet.omitted, sheet.scale), (0, 20.0));
    // Without joints: 3000 below, 3000 above, the ends and the step.
    assert!((length(&open, LineKind::Edge) - 14_000.0).abs() < 1.0);
    assert!((length(&sheet, LineKind::Edge) - 12_000.0).abs() < 1.0);
    let floor = strip(&sheet);
    let own = || sheet.texts.iter().filter(|text| text.at.y > floor);
    assert!(own().all(|text| (text.height - 2.0).abs() < NEAR));
    assert!(own().any(|text| text.content == "45°"));
    // The marks stand in the order of their heights, those that are 10 apart moved to rows of their own.
    let row = |text: &str| own().find(|own| own.content == text).unwrap().at.y;
    let rows = ["±0.00 floor", "+1.99 rim", "+2.00 top", "+2.01 edge"].map(row);
    assert!(
        rows.windows(2).all(|pair| pair[1] - pair[0] > 2.5),
        "{rows:?}"
    );
    // The middle one of the three keeps its height: 2000 are 100 mm.
    assert!((rows[2] - rows[0] - 100.0).abs() < NEAR, "{rows:?}");
    // The ground goes beyond both sides of the 150 mm of the front.
    let ground = of_kind(&sheet, LineKind::Cut);
    assert!((ground[0][1].x - ground[0][0].x) > 155.0);
}

/// Two posts of 100 by 100 from -500 to 2000, at x = 0 and x = 1000. A sill 30 high stands 40 out of the left side
/// of the first one.
#[test]
fn a_plan_for_a_permit_shows_bodies_and_not_what_hides_in_the_ground_or_hardly_stands_out() {
    let post = |x: f64| {
        let (from, to) = (v(x, 0.0, -500.0), v(x + 100.0, 100.0, 2000.0));
        beam(("1", "Post"), from, to, DVec3::Z)
    };
    let (first, other) = (post(0.0), post(1000.0));
    let (from, to) = (v(-40.0, 50.0, 900.0), v(60.0, 80.0, 930.0));
    let sill = beam(("2", "Sill"), from, to, DVec3::X);

    // From the front both posts have four sides. 500 of the upright ones and the lower ends lie in the ground.
    let view = PlanView {
        dimensions: Dimensions::None,
        numbers: false,
        flush: true,
        ground: Some(0.0),
        dug: vec![[0.0, 100.0], [1000.0, 1100.0]]
            .into_iter()
            .map(|ends| ends.map(|x| v(x, 0.0, 0.0)))
            .collect(),
        faces: vec![WallFace {
            foot: v(0.0, 0.0, -500.0),
            top: v(0.0, 0.0, 2000.0),
            out: -DVec3::X,
        }],
        ..PlanView::new(Direction::Front)
    };
    let mut drawing = input(vec![first.clone(), other.clone(), sill], vec![view]);
    drawing.largest_scale = Some(100.0);
    let sheet = plan(&drawing, Paper::A4);
    assert_eq!(sheet.scale, 100.0);
    assert!((length(&sheet, LineKind::Hidden) - (4.0 * 500.0 + 200.0)).abs() < 1.0);
    // The ground goes 5 mm on the paper beyond the view, which begins with the sill at -40, and leaves
    // out each post, but not the 900 between them.
    assert!((length(&sheet, LineKind::Cut) - (540.0 + 900.0 + 500.0)).abs() < 1.0);
    let left = of_kind(&sheet, LineKind::Edge).concat();
    let ends = around(left);
    assert!((ends.1.x - ends.0.x - 11.0).abs() < 0.01, "{ends:?}");

    // From above, 300 around the first post is one body: it hides that post, but not the other one. The outline is
    // 4 · 300 and the other post has 4 · 100. The lines in the body cross each other.
    let ring = [
        (-100.0, -100.0),
        (200.0, -100.0),
        (200.0, 200.0),
        (-100.0, 200.0),
    ];
    let ring = ring.map(|(x, y)| v(x, y, 1000.0));
    let view = PlanView {
        dimensions: Dimensions::None,
        numbers: false,
        closed: Some(vec![ring.to_vec()]),
        ..section(Direction::Top, v(0.0, 0.0, 1000.0), None)
    };
    let mut drawing = input(vec![first, other], vec![view]);
    drawing.largest_scale = Some(20.0);
    let sheet = plan(&drawing, Paper::A4);
    assert!((length(&sheet, LineKind::Cut) - 1600.0).abs() < 1.0);
    let body = 300.0 / sheet.scale;
    let start = around(of_kind(&sheet, LineKind::Cut).concat()).0;
    let inside = of_kind(&sheet, LineKind::Hatch).into_iter();
    let inside = inside.filter(|line| line[0].x < start.x + body);
    let rising = inside.map(|line| (line[1] - line[0]).x * (line[1] - line[0]).y > 0.0);
    let rising: Vec<bool> = rising.collect();
    let up = rising.iter().filter(|is_up| **is_up).count();
    assert!(up > 5 && rising.len() - up > 5, "{up} of {}", rising.len());
}

// A timber of 3270 × 160 × 2460 that older versions measured along X, Y and Z. At 0.0001 degrees that gives 0.006 more,
// which nobody reads; at 23 degrees 3072.6 × 1425, and along Y the first two figures change places. At a slope
// of 4 in 100 its height reads otherwise.
#[test]
fn a_print_is_out_of_date_only_if_its_size_reads_otherwise() {
    let tilt = 0.04_f64.atan();
    for (degrees, slope, is_new) in [
        (0.0, 0.0, false),
        (0.0001, 0.0, false),
        (23.0, 0.0, true),
        (90.0, 0.0, true),
        (0.0, tilt, true),
    ] {
        let angle = f64::to_radians(degrees);
        let along = v(
            angle.cos() * slope.cos(),
            angle.sin() * slope.cos(),
            slope.sin(),
        );
        let across = v(-angle.sin(), angle.cos(), 0.0);
        let frame = Frame::new(DVec3::ZERO, along, across).unwrap();
        let outline = solid::rectangle(DVec2::ZERO, DVec2::new(3270.0, 2460.0));
        let part = timber(("1", "Wand"), frame, &outline, 160.0, &[]);
        let state = |measured_anew| {
            let own = input(vec![part.clone()], vec![PlanView::new(Direction::Front)]);
            let axes = Some([frame.x(), frame.y(), frame.z()]);
            PlanInput {
                axes,
                measured_anew,
                ..own
            }
            .fingerprint()
        };
        assert_eq!(state(true) != state(false), is_new, "{degrees} {slope}");
    }
}
