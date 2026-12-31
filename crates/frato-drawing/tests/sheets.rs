//! All values are derived by hand: a length on the paper is the length of the part divided by the
//! scale, heights count from the underside, lengths from the left end.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)] // test helpers

mod solid;

use std::sync::Arc;

use Orientation::{Auto, Landscape, Upright};
use frato_drawing::{
    Blank, ByHand, Clash, Direction, DrawingError, Feature, Language, Line, LineKind, MAX_FEATURES,
    MadeBy, OldParts, Orientation, OutlineEdge, Paper, PartArrangement, PartRow, PlanInput,
    PlanView, SeenPart, Sheet, SheetSettings, Text, Thing, ThingKind, part_sheet, plan_sheet,
    to_dxf, to_pdf, to_svg,
};
use frato_geom::{Convex, Cut, DVec2, DVec3, Frame, Plane, Region, Shape, SharedBrep};
use solid::{Hole, Solid, circle, prism, rectangle, reversed, row};

/// The upper edge of the strip with title block and end views.
const STRIP: f64 = 56.0;

fn beam(length: f64, width: f64, height: f64) -> Blank {
    Blank::Rect {
        length,
        width,
        height,
    }
}

/// A beam whose side seen from the front is `outline` in X and Z, with round holes through Y.
fn profile(
    blank: Blank,
    outline: &[(f64, f64)],
    holes: &[(f64, f64, f64)],
    cuts: &[Cut],
) -> PartRow {
    let width = blank.bounds().size().y;
    let corners: Vec<DVec2> = outline.iter().map(|p| DVec2::from(*p)).collect();
    let round: Vec<Hole> = holes
        .iter()
        .map(|(x, z, diameter)| Hole::round(DVec2::new(*x, *z), *diameter))
        .collect();
    let lift = |p: DVec2| DVec3::new(p.x, 0.0, p.y);
    let mesh = prism(&corners, &round, lift, DVec3::Y * width);
    let features = made_by(&blank, cuts);
    row("Balken", "1", blank, mesh, features)
}

fn made_by(blank: &Blank, cuts: &[Cut]) -> Vec<Feature> {
    Feature::from_cuts(blank, 0.0, cuts).unwrap()
}

/// The only cut of a joint.
fn by(joint: u64) -> Option<MadeBy> {
    Some(MadeBy {
        joint,
        ..MadeBy::default()
    })
}

fn plain(length: f64, width: f64, height: f64) -> PartRow {
    let outline = [(0.0, 0.0), (length, 0.0), (length, height), (0.0, height)];
    profile(beam(length, width, height), &outline, &[], &[])
}

fn block(from: (f64, f64, f64), to: (f64, f64, f64)) -> Cut {
    let (from, to) = (DVec3::from(from), DVec3::from(to));
    let frame = Frame::new(from, DVec3::X, DVec3::Y).unwrap();
    Cut::Remove(Shape::block(frame, to - from).unwrap())
}

fn trim(point: (f64, f64, f64), normal: (f64, f64, f64)) -> Cut {
    Cut::Trim(Plane::new(point.into(), normal.into()).unwrap())
}

/// A drill of this length that starts at `from`.
fn drill(from: (f64, f64, f64), direction: DVec3, diameter: f64, length: f64) -> Cut {
    let x = direction.any_orthonormal_vector();
    let frame = Frame::new(from.into(), x, direction.cross(x)).unwrap();
    Cut::Remove(Shape::cylinder(frame, diameter / 2.0, length).unwrap())
}

fn sheet(part: &PartRow, paper: Paper) -> Sheet {
    let settings = SheetSettings {
        paper,
        language: Language::English,
        ..SheetSettings::default()
    };
    part_sheet(part, &settings).unwrap()
}

fn has(sheet: &Sheet, text: &str) -> bool {
    sheet.texts.iter().any(|t| t.content == text)
}

/// The middles of the ticks on the dimension lines.
fn ticks(sheet: &Sheet) -> Vec<DVec2> {
    let quads = sheet.fills.iter().filter(|fill| fill.points.len() == 4);
    quads
        .map(|q| q.points.iter().sum::<DVec2>() / 4.0)
        .collect()
}

/// The straight pieces of one kind that lie in the four side views.
fn pieces(sheet: &Sheet, kind: LineKind) -> Vec<(DVec2, DVec2)> {
    let lines = sheet.lines.iter().filter(|line| line.kind == kind);
    lines
        .flat_map(|line| line.points.windows(2).map(|p| (p[0], p[1])))
        .filter(|(a, _)| a.y > STRIP)
        .collect()
}

/// Lower left and upper right corner of every side view, from the top of the sheet.
fn views(sheet: &Sheet) -> Vec<(DVec2, DVec2)> {
    let visible = pieces(sheet, LineKind::Visible);
    let level: Vec<_> = visible
        .iter()
        .filter(|(a, b)| (a.y - b.y).abs() < 1e-6)
        .collect();
    let ends = || level.iter().flat_map(|(a, b)| [a.x, b.x]);
    let left = ends().fold(f64::MAX, f64::min);
    let right = ends().fold(f64::MIN, f64::max);
    // The long edges of all sides start at the left end.
    let mut heights: Vec<f64> = level
        .iter()
        .filter(|(a, b)| (a.x.min(b.x) - left).abs() < 1e-6)
        .map(|(a, _)| a.y)
        .collect();
    heights.sort_by(|a, b| b.total_cmp(a));
    heights.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    heights
        .chunks(2)
        .map(|y| (DVec2::new(left, y[1]), DVec2::new(right, y[0])))
        .collect()
}

#[test]
fn dimensions_end_where_the_cuts_are() {
    // 45 degrees at the right end: 1000 long below, 900 above. A hole through the front.
    let outline = [(0.0, 0.0), (1000.0, 0.0), (900.0, 100.0), (0.0, 100.0)];
    let cuts = [
        trim((1000.0, 0.0, 0.0), (1.0, 0.0, 1.0)),
        drill((300.0, -10.0, 70.0), DVec3::Y, 20.0, 80.0),
    ];
    let part = profile(
        beam(1000.0, 60.0, 100.0),
        &outline,
        &[(300.0, 70.0, 20.0)],
        &cuts,
    );
    let sheet = sheet(&part, Paper::A4);
    // 1:5 is the first scale at which 2 * (100 + 60) mm of sides fit.
    assert_eq!(sheet.scale, 5.0);
    let (low, high) = views(&sheet)[0];
    assert!((high - low - DVec2::new(200.0, 20.0)).length() < 1e-6);
    let ticks = ticks(&sheet);
    for (text, along) in [("300", 60.0), ("900", 180.0), ("1000", 200.0)] {
        let at = low.x + along;
        let above = |p: &&DVec2| p.y > high.y && (p.x - at).abs() < 1e-6;
        assert!(ticks.iter().any(|p| above(&p)), "no tick for {text}");
        let labelled = sheet.texts.iter().any(|t| {
            let (from, to) = t.bounds();
            t.content == text && from.y > high.y && from.x < at && to.x > at
        });
        assert!(labelled, "{text} does not stand at its tick");
    }
    // The hole is 70 above the underside, 14 on the paper.
    assert!(has(&sheet, "70") && has(&sheet, "Ø20, through"));
    let hole = |p: &DVec2| (p.y - low.y - 14.0).abs() < 1e-6 && p.x > low.x && p.x < high.x;
    assert!(ticks.iter().any(hole));
}

#[test]
fn a_blind_mortise_is_dashed_from_the_side_and_seen_from_above() {
    // 100 x 40 and 40 deep, from the top.
    let mut solid = Solid::default();
    let level = |outline: Vec<DVec2>, z: f64| -> Vec<DVec3> {
        outline.iter().map(|p| p.extend(z)).collect()
    };
    let whole = |z| level(rectangle(DVec2::ZERO, DVec2::new(600.0, 80.0)), z);
    let mouth = |z| {
        level(
            rectangle(DVec2::new(200.0, 20.0), DVec2::new(300.0, 60.0)),
            z,
        )
    };
    solid.face(vec![whole(100.0), reversed(mouth(100.0))]);
    solid.face(vec![reversed(whole(0.0))]);
    solid.walls(&reversed(whole(0.0)), &reversed(whole(100.0)), false);
    solid.walls(&mouth(60.0), &mouth(100.0), false);
    solid.face(vec![mouth(60.0)]);
    let blank = beam(600.0, 80.0, 100.0);
    let cut = block((200.0, 20.0, 60.0), (300.0, 60.0, 110.0));
    let features = made_by(&blank, &[cut]);
    let sheet = sheet(
        &row("Balken", "1", blank, solid.mesh(), features),
        Paper::A4,
    );
    assert_eq!(sheet.scale, 5.0);
    let views = views(&sheet);
    // The outline of the mortise in millimetres of paper from the lower left corner of a view:
    // in front 8 deep from the upper edge, from above and below 4 from both edges.
    for (view, low, high, kind) in [
        (0, (40.0, 12.0), (60.0, 20.0), LineKind::Hidden),
        (1, (40.0, 4.0), (60.0, 12.0), LineKind::Visible),
        (2, (40.0, 0.0), (60.0, 8.0), LineKind::Hidden),
        (3, (40.0, 4.0), (60.0, 12.0), LineKind::Hidden),
    ] {
        let corner = views[view].0;
        let (low, high) = (corner + DVec2::from(low), corner + DVec2::from(high));
        let within = |p: DVec2| p.cmpge(low - 1e-6).all() && p.cmple(high + 1e-6).all();
        for other in [LineKind::Hidden, LineKind::Visible] {
            let sides = pieces(&sheet, other)
                .into_iter()
                .filter(|(a, b)| within(*a) && within(*b) && (a.x - b.x).abs() < 1e-6)
                .map(|(a, b)| (a.x - low.x).min(high.x - a.x).abs() + (a.y - b.y).abs());
            let length: f64 = sides.sum();
            // Both short sides over the full depth, and only as one kind.
            let expected = if other == kind { 16.0 } else { 0.0 };
            assert!(
                (length - expected).abs() < 1e-6,
                "view {view}, {other:?}: {length}"
            );
        }
    }
}

#[test]
fn lengths_run_from_the_left_end_of_the_finished_part() {
    // The left end is cut off at 50, so a notch from 250 to 300 lies 200 to 250 from the end.
    let outline = [
        (50.0, 0.0),
        (1000.0, 0.0),
        (1000.0, 100.0),
        (600.0, 100.0),
        (600.0, 80.0),
        (500.0, 80.0),
        (500.0, 100.0),
        (300.0, 100.0),
        (300.0, 80.0),
        (250.0, 80.0),
        (250.0, 100.0),
        (50.0, 100.0),
    ];
    let cuts = [
        trim((50.0, 0.0, 0.0), (-1.0, 0.0, 0.0)),
        block((250.0, -10.0, 80.0), (300.0, 70.0, 110.0)),
        block((500.0, -10.0, 80.0), (600.0, 70.0, 110.0)),
    ];
    let part = profile(beam(1000.0, 60.0, 100.0), &outline, &[], &cuts);
    let sheet = sheet(&part, Paper::A4);
    for text in ["200", "250", "450", "550", "950"] {
        assert!(has(&sheet, text), "{text} is missing");
    }
    // Neither single distances nor places on the uncut beam.
    for text in ["50", "300", "500", "600"] {
        assert!(!has(&sheet, text), "{text} is shown");
    }
    // Nobody saws it too short: in the title and over the view it stands with the next tenth.
    let written = |length: f64| {
        let sheet = self::sheet(&plain(length, 60.0, 100.0), Paper::A4);
        let texts = sheet.texts.into_iter().map(|text| text.content);
        texts
            .filter(|text| text.starts_with("4000"))
            .collect::<Vec<_>>()
    };
    assert_eq!(written(4000.04), ["4000.1", "4000.1"]);
    assert_eq!(written(4000.0004), ["4000", "4000"]);
}

#[test]
fn the_scale_fills_the_sheet() {
    let panel = |length: f64, width: f64| {
        let corners = rectangle(DVec2::ZERO, DVec2::new(length, width));
        let mesh = prism(&corners, &[], |p| p.extend(0.0), DVec3::Z * 20.0);
        let blank = Blank::Panel {
            outline: Region::rectangle(length, width).unwrap(),
            thickness: 20.0,
        };
        row("Platte", "2", blank, mesh, Vec::new())
    };
    // The four sides of a beam are twice (width + height) high; they need less than 142 mm on A4
    // and 229 mm on A3. The length has 238.6 and 361.6 mm; a beam loses its middle, a panel does not. On upright paper
    // the two change places: 229 mm for the sides on A4, 151.6 for the length.
    for (part, paper, orientation, scale, shortened, is_upright) in [
        (
            plain(100.0, 40.0, 40.0),
            Paper::A4,
            Landscape,
            2.0,
            false,
            false,
        ),
        (
            plain(1000.0, 60.0, 100.0),
            Paper::A4,
            Landscape,
            5.0,
            false,
            false,
        ),
        (
            plain(1000.0, 60.0, 100.0),
            Paper::A3,
            Landscape,
            2.0,
            true,
            false,
        ),
        (
            plain(6000.0, 120.0, 240.0),
            Paper::A4,
            Landscape,
            10.0,
            true,
            false,
        ),
        (
            panel(2400.0, 1250.0),
            Paper::A4,
            Landscape,
            20.0,
            false,
            false,
        ),
        (
            panel(12_000.0, 3000.0),
            Paper::A4,
            Landscape,
            100.0,
            false,
            false,
        ),
        // The sides are 160 high at 1:2. 1000 have no room there as a whole, 250 have.
        (
            plain(1000.0, 60.0, 100.0),
            Paper::A4,
            Upright,
            2.0,
            true,
            true,
        ),
        (
            plain(1000.0, 60.0, 100.0),
            Paper::A4,
            Auto,
            5.0,
            false,
            false,
        ),
        (plain(250.0, 60.0, 100.0), Paper::A4, Auto, 2.0, false, true),
        (
            plain(6000.0, 120.0, 240.0),
            Paper::A4,
            Auto,
            10.0,
            true,
            false,
        ),
    ] {
        let settings = SheetSettings {
            paper,
            orientation,
            ..SheetSettings::default()
        };
        let sheet = part_sheet(&part, &settings).unwrap();
        let what = format!(
            "{} on {paper:?}, {orientation:?}",
            part.blank.bounds().size()
        );
        let found = (sheet.scale, sheet.shortened, sheet.size.y > sheet.size.x);
        assert_eq!(found, (scale, shortened, is_upright), "{what}");
    }
}

#[test]
fn a_shortened_beam_keeps_its_numbers_and_its_cuts() {
    let outline = [
        (0.0, 0.0),
        (6000.0, 0.0),
        (6000.0, 200.0),
        (4100.0, 200.0),
        (4100.0, 160.0),
        (4000.0, 160.0),
        (4000.0, 200.0),
        (2120.0, 200.0),
        (2120.0, 160.0),
        (2000.0, 160.0),
        (2000.0, 200.0),
        (0.0, 200.0),
    ];
    let cuts = [
        block((2000.0, -10.0, 160.0), (2120.0, 110.0, 210.0)),
        block((4000.0, -10.0, 160.0), (4100.0, 110.0, 210.0)),
    ];
    let part = profile(beam(6000.0, 100.0, 200.0), &outline, &[], &cuts);
    let sheet = sheet(&part, Paper::A4);
    assert!(sheet.shortened);
    assert_eq!(sheet.scale, 10.0);
    let (_, high) = views(&sheet)[0];
    let tick = |text: &str| {
        let label = sheet
            .texts
            .iter()
            .find(|t| t.content == text && t.at.y > high.y && t.at.y < high.y + 10.0);
        let middle = label.unwrap_or_else(|| panic!("no {text}")).bounds();
        let middle = f64::midpoint(middle.0.x, middle.1.x);
        ticks(&sheet)
            .into_iter()
            .filter(|p| p.y > high.y && p.y < high.y + 10.0)
            .min_by(|a, b| (a.x - middle).abs().total_cmp(&(b.x - middle).abs()))
            .unwrap()
            .x
    };
    // The notches keep their size of 12 and 10 mm, the 188 mm between them do not.
    assert!((tick("2120") - tick("2000") - 12.0).abs() < 1e-6);
    assert!((tick("4100") - tick("4000") - 10.0).abs() < 1e-6);
    assert!(tick("4000") - tick("2120") < 100.0);
    assert!(has(&sheet, "6000"));
    // On both sides of the break the numbers stand at the edges they belong to.
    let edges = pieces(&sheet, LineKind::Visible);
    for text in ["2000", "2120", "4000", "4100"] {
        let x = tick(text);
        let upright = |(a, b): &(DVec2, DVec2)| (a.x - x).abs() + (b.x - x).abs() < 1e-6;
        assert!(edges.iter().any(upright), "no edge at {text}");
    }
}

#[test]
fn the_overview_of_a_long_beam_is_a_closed_box() {
    // Three of the six sides of a box can be seen, with nine edges between and around them. The
    // picture is made from a shortened mesh, whose ends must not get lost.
    let sheet = sheet(&plain(6000.0, 100.0, 200.0), Paper::A4);
    let below = |line: &&Line| line.kind == LineKind::Visible && line.points[0].y < STRIP;
    let edges = sheet.lines.iter().filter(below);
    assert_eq!(edges.map(|line| line.points.len() - 1).sum::<usize>(), 9);
}

#[test]
fn a_panel_shows_its_reverse_only_if_there_is_work_on_it() {
    let hole = [Hole::round(DVec2::new(300.0, 200.0), 40.0)];
    let corners = rectangle(DVec2::ZERO, DVec2::new(1000.0, 600.0));
    let mesh = prism(&corners, &hole, |p| p.extend(0.0), DVec3::Z * 30.0);
    let blank = Blank::Panel {
        outline: Region::rectangle(1000.0, 600.0).unwrap(),
        thickness: 30.0,
    };
    let through = drill((300.0, 200.0, -10.0), DVec3::Z, 40.0, 50.0);
    let from_above = drill((700.0, 200.0, 40.0), DVec3::NEG_Z, 40.0, 25.0);
    let from_below = drill((700.0, 200.0, -10.0), DVec3::Z, 40.0, 25.0);
    for (cuts, reverse) in [
        (vec![through.clone()], false),
        (vec![through.clone(), from_above], false),
        (vec![through, from_below], true),
    ] {
        let features = made_by(&blank, &cuts);
        let part = row("Platte", "2", blank.clone(), mesh.clone(), features);
        assert_eq!(has(&sheet(&part, Paper::A4), "Reverse"), reverse);
    }
}

#[test]
fn a_height_the_end_does_not_show_stands_on_the_side() {
    // A hook: from the end one sees the ledge at 55, but not the one at 30 behind it. Both count
    // from the upper edge, which the cut opens.
    let outline = [
        (0.0, 0.0),
        (1000.0, 0.0),
        (1000.0, 55.0),
        (850.0, 55.0),
        (850.0, 30.0),
        (700.0, 30.0),
        (700.0, 100.0),
        (0.0, 100.0),
    ];
    let gone = [
        (700.0, 30.0),
        (850.0, 30.0),
        (850.0, 55.0),
        (1010.0, 55.0),
        (1010.0, 110.0),
        (700.0, 110.0),
    ];
    let region = Region::new(gone.map(DVec2::from).to_vec(), Vec::new()).unwrap();
    let front = Frame::new(DVec3::new(0.0, 70.0, 0.0), DVec3::X, DVec3::Z).unwrap();
    let cut = Cut::Remove(Shape::prism(front, region, 80.0).unwrap());
    let part = profile(beam(1000.0, 60.0, 100.0), &outline, &[], &[cut]);
    let sheet = sheet(&part, Paper::A4);
    for text in ["45", "70"] {
        let on_side = |t: &Text| t.content == text && t.at.y > STRIP;
        assert!(sheet.texts.iter().any(on_side), "{text} is missing");
    }
}

/// A beam of 60 × 200 with notches from above whose corners lie at these places, each by a joint of its own, from the number `first`
/// on. They are 60 deep: the sides rise 3 in 4 and 4 in 3, so that one begins 45 before its corner and ends 80 behind it.
fn row_of_recesses(corners: &[f64], first: u64) -> PartRow {
    let mut outline = vec![(0.0, 0.0), (3000.0, 0.0), (3000.0, 200.0)];
    for x in corners.iter().rev() {
        outline.extend([(x + 80.0, 200.0), (*x, 140.0), (x - 45.0, 200.0)]);
    }
    outline.push((0.0, 200.0));
    let cut = |x: &f64| {
        let along = DVec3::new(0.8, 0.0, 0.6);
        let frame = Frame::new(DVec3::new(*x, -10.0, 140.0), along, DVec3::Y).unwrap();
        Cut::Remove(Shape::block(frame, DVec3::new(200.0, 80.0, 200.0)).unwrap())
    };
    let cuts: Vec<Cut> = corners.iter().map(cut).collect();
    let mut part = profile(beam(3000.0, 60.0, 200.0), &outline, &[], &cuts);
    part.made_by = (first..).take(corners.len()).map(by).collect();
    part
}

/// From four equal ones on only the first has all its places, as the housings of a stair.
#[test]
fn equal_recesses_in_a_row_are_dimensioned_once() {
    for count in [3, 5] {
        let corners: Vec<f64> = (0..count).map(|k| 300.0 + 500.0 * f64::from(k)).collect();
        let part = row_of_recesses(&corners, 11);
        let sheet = sheet(&part, Paper::A3);
        assert_eq!(sheet.omitted, 0);
        for (index, x) in corners.iter().enumerate() {
            assert!(has(&sheet, &format!("{}", x - 45.0)), "start of {index}");
            let is_full = index == 0 || count == 3;
            assert_eq!(has(&sheet, &format!("{x}")), is_full, "corner of {index}");
            assert_eq!(
                has(&sheet, &format!("{}", x + 80.0)),
                is_full,
                "end of {index}"
            );
        }
        assert_eq!(has(&sheet, "5× every 500"), count == 5);
    }
}

#[test]
fn a_change_of_a_row_stays_when_its_first_recess_goes() {
    let settings = SheetSettings {
        paper: Paper::A3,
        ..SheetSettings::default()
    };
    let corners = [300.0, 800.0, 1300.0, 1800.0, 2300.0];
    let seen = |part: PartRow| SeenPart::new(Arc::new(part), Language::English).unwrap();
    let before = seen(row_of_recesses(&corners, 11))
        .sheet(&settings)
        .unwrap();
    let written = |sheet: &Sheet, text: &str| -> usize {
        let texts = sheet.texts.iter().filter(|own| own.content.contains(text));
        texts.count()
    };
    let is_row = |own: &&Thing| own.is_row && own.key.starts_with("side-1/note/");
    let note = before.things.iter().find(is_row).unwrap();
    assert_eq!(note.key, "side-1/note/j11");
    // At the front, above and at the back.
    assert_eq!(written(&before, "5× every 500"), 3);
    let change = ByHand {
        key: note.key.clone(),
        also: note.also.clone(),
        is_hidden: true,
        ..ByHand::default()
    };
    // Joint 11 is deleted. The note is that of joint 12 now, and it is hidden at the front only.
    let part = seen(row_of_recesses(&corners[1..], 12));
    let own = before.part.unwrap();
    let after = part.arranged(&settings, &own, &[change]).unwrap();
    assert!(after.asleep.is_empty());
    assert_eq!(written(&after, "4× every 500"), 2);
}

#[test]
fn a_change_goes_to_all_that_is_left_of_a_row_and_never_to_a_neighbour() {
    let settings = SheetSettings::default();
    let seen = |part: PartRow| SeenPart::new(Arc::new(part), Language::English).unwrap();
    let change = |thing: &Thing| ByHand {
        key: thing.key.clone(),
        also: thing.also.clone(),
        by: DVec2::new(5.0, 0.0),
        ..ByHand::default()
    };
    // Four equal recesses share the dimension of their depth. Three have one each, and all of them move.
    let corners = [300.0, 800.0, 1300.0, 1800.0];
    let before = seen(row_of_recesses(&corners, 11));
    let before = before.sheet(&settings).unwrap();
    let is_height = |own: &&Thing| own.is_row && own.key.starts_with("side-1/heights/");
    let shared: Vec<&Thing> = before.things.iter().filter(is_height).collect();
    assert_eq!(shared.len(), 1);
    let part = seen(row_of_recesses(&corners[1..], 12));
    let own = before.part.clone().unwrap();
    let after = part.arranged(&settings, &own, &[change(shared[0])]);
    let after = after.unwrap();
    let moved = after.things.iter().filter(is_height);
    let moved: Vec<f64> = moved.map(|own| own.moved.x).collect();
    assert_eq!(moved, [5.0; 3]);

    // Two marks with one text, of which the left one goes. A text that looks like such a key is none.
    let marked = |places: &[f64]| {
        let mut part = plain(3000.0, 80.0, 200.0);
        let label = |x: &f64| Feature::Point {
            label: "A".to_owned(),
            point: DVec3::new(*x, 0.0, 100.0),
        };
        part.features = places.iter().map(label).collect();
        part.features.push(Feature::Point {
            label: "A~1of2".to_owned(),
            point: DVec3::new(2500.0, 0.0, 100.0),
        });
        seen(part)
    };
    let before = marked(&[500.0, 1500.0]).sheet(&settings).unwrap();
    let is_mark = |own: &&Thing| own.key.starts_with("side-1/note/point-");
    let marks: Vec<&Thing> = before.things.iter().filter(is_mark).collect();
    let mut keys: Vec<&str> = marks.iter().map(|own| own.key.as_str()).collect();
    keys.sort_unstable();
    let expected = ["point-A_1of2", "point-A~1of2", "point-A~2of2"];
    assert_eq!(keys, expected.map(|own| format!("side-1/note/{own}")));
    let twins = marks.iter().filter(|own| own.key.contains('~'));
    let changes: Vec<ByHand> = twins.map(|own| change(own)).collect();
    let own = before.part.clone().unwrap();
    let after = marked(&[1500.0]).arranged(&settings, &own, &changes);
    let after = after.unwrap();
    assert_eq!(after.asleep, [0, 1]);
    assert!(after.things.iter().all(|own| own.moved == DVec2::ZERO));

    // Nothing tells two at one place from each other, so a change belongs to both.
    let same = marked(&[500.0, 1500.0, 500.0]);
    let before = same.sheet(&settings).unwrap();
    let own = before.part.clone().unwrap();
    let is_one = |own: &&Thing| own.key == "side-1/note/point-A~1-2of3";
    let changes = [change(before.things.iter().find(is_one).unwrap())];
    let after = same.arranged(&settings, &own, &changes).unwrap();
    let moved = after.things.iter().filter(|own| own.moved != DVec2::ZERO);
    let moved: Vec<&str> = moved.map(|own| own.key.as_str()).collect();
    assert_eq!(moved, ["side-1/note/point-A~1-2of3"; 2]);
}

/// Three bolts of joint 11 at 500, 1200 and 2100, whose holes have the numbers 0, 4 and 8 in every part they go through.
#[test]
fn a_change_at_a_hole_stays_with_it_when_another_one_of_its_joint_goes() {
    let settings = SheetSettings::default();
    let bored = |bores: &[(f64, u32)]| {
        let outline = [(0.0, 0.0), (3000.0, 0.0), (3000.0, 200.0), (0.0, 200.0)];
        let holes: Vec<_> = bores.iter().map(|(x, _)| (*x, 100.0, 14.0)).collect();
        let drills = bores
            .iter()
            .map(|(x, _)| drill((*x, -10.0, 100.0), DVec3::Y, 14.0, 100.0));
        let drills: Vec<Cut> = drills.collect();
        let mut part = profile(beam(3000.0, 80.0, 200.0), &outline, &holes, &drills);
        let roles = bores.iter().map(|(_, role)| *role);
        let made_by = roles.map(|role| MadeBy {
            role,
            ..by(11).unwrap()
        });
        part.made_by = made_by.map(Some).collect();
        SeenPart::new(Arc::new(part), Language::English).unwrap()
    };
    let before = bored(&[(500.0, 0), (1200.0, 4), (2100.0, 8)]);
    let before = before.sheet(&settings).unwrap();
    let second = before.things.iter().find(|own| own.text == "1200").unwrap();
    assert!(second.key.contains("/j11c5"), "{}", second.key);
    let change = ByHand {
        key: second.key.clone(),
        also: second.also.clone(),
        is_hidden: true,
        ..ByHand::default()
    };
    let own = before.part.clone().unwrap();
    for (left, hidden, asleep) in [
        (vec![(1200.0, 4), (2100.0, 8)], vec!["1200"], vec![]),
        (vec![(500.0, 0), (2100.0, 8)], vec![], vec![0]),
    ] {
        let after = bored(&left).arranged(&settings, &own, std::slice::from_ref(&change));
        let after = after.unwrap();
        let found = after.things.iter().filter(|own| own.is_hidden);
        let found: Vec<&str> = found.map(|own| own.text.as_str()).collect();
        assert_eq!((found, after.asleep), (hidden, asleep), "{left:?}");
    }
}

/// A panel of 1000 x 600 without its corner behind 600 along its length, by its third edge. A rebate moves the piece from 200 to 500
/// of its first edge 25 outwards, which makes four corners more.
#[test]
fn an_edge_of_a_panel_keeps_its_key_when_a_rebate_divides_another_one() {
    let made = |role: u32| {
        OutlineEdge::Made(MadeBy {
            role,
            ..by(5).unwrap()
        })
    };
    let drawn = OutlineEdge::Drawn;
    let rest = [(1000.0, 0.0), (1000.0, 400.0), (600.0, 600.0), (0.0, 600.0)];
    let moved = [(200.0, 0.0), (200.0, -25.0), (500.0, -25.0), (500.0, 0.0)];
    let edges = [drawn(0), made(2), made(1), made(3), drawn(0)];
    let edges = edges.into_iter().chain([1, 2, 3, 4].map(drawn)).collect();
    for (moved, edges) in [(&moved[..0], Vec::new()), (&moved, edges)] {
        let corners = [(0.0, 0.0)].iter().chain(moved).chain(&rest);
        let corners: Vec<DVec2> = corners.map(|p| DVec2::from(*p)).collect();
        let mesh = prism(&corners, &[], |p| p.extend(0.0), DVec3::Z * 30.0);
        let blank = Blank::Panel {
            outline: Region::new(corners, Vec::new()).unwrap(),
            thickness: 30.0,
        };
        let mut part = row("Platte", "2", blank, mesh, Vec::new());
        part.edges = edges;
        let sheet = sheet(&part, Paper::A4);
        let values = sheet.things.iter().filter(|own| {
            own.kind == ThingKind::Value
                && own.key.starts_with("face/chain/above/")
                && own.text == "600"
        });
        let keys: Vec<&str> = values.map(|own| own.key.as_str()).collect();
        assert_eq!(keys, ["face/chain/above/o3/o4"], "{} more", moved.len());
    }
}

/// A rafter of 80 × 200 with a birdsmouth whose corner lies 48 above the underside at `mouth`, by joint 7, and a plumb cut at
/// the end, by joint 9. The seat rises 3 in 4, so the mouth opens from 36 before its corner to 64 behind it; the upper edge
/// ends 150 before the lower one.
fn rafter(length: f64, mouth: f64) -> PartRow {
    let outline = [
        (0.0, 0.0),
        (mouth - 36.0, 0.0),
        (mouth, 48.0),
        (mouth + 64.0, 0.0),
        (length, 0.0),
        (length - 150.0, 200.0),
        (0.0, 200.0),
    ];
    let (seat, heel) = (DVec3::new(0.8, 0.0, -0.6), DVec3::new(-0.6, 0.0, -0.8));
    let frame = Frame::new(DVec3::new(mouth, -10.0, 48.0), seat, heel).unwrap();
    let cuts = [
        Cut::Remove(Shape::block(frame, DVec3::new(200.0, 200.0, 100.0)).unwrap()),
        trim((length, 0.0, 0.0), (0.8, 0.0, 0.6)),
    ];
    let mut part = profile(beam(length, 80.0, 200.0), &outline, &[], &cuts);
    part.made_by = vec![by(7), by(9)];
    part
}

/// The keys of the values on the lengths of the sides, each with its value.
fn lengths(sheet: &Sheet) -> Vec<(&str, &str)> {
    let things = sheet.things.iter();
    let things = things.filter(|own| own.kind == ThingKind::Value && own.key.contains("/chain/"));
    let things = things.filter(|own| own.key.starts_with("side-"));
    things
        .map(|own| (own.key.as_str(), own.text.as_str()))
        .collect()
}

#[test]
fn a_place_keeps_its_key_wherever_it_goes() {
    // The face of the birdsmouth that looks to the end meets the underside before its corner, the other one behind it.
    let part = rafter(5200.0, 900.0);
    let expected = [
        ("side-1/chain/above/start", "0"),
        ("side-1/chain/above/j9/top", "5050"),
        ("side-1/chain/below/start", "0"),
        ("side-1/chain/below/j7/to-end/under", "864"),
        ("side-1/chain/below/j7/to-end.to-start", "900"),
        ("side-1/chain/below/j7/to-start/under", "964"),
        ("side-1/chain/below/end", "5200"),
        ("side-2/chain/above/start", "0"),
        ("side-2/chain/above/j9/back", "5050"),
        // The back is seen with the underside up.
        ("side-3/chain/above/start", "0"),
        ("side-3/chain/above/j7/to-end/under", "864"),
        ("side-3/chain/above/j7/to-end.to-start", "900"),
        ("side-3/chain/above/j7/to-start/under", "964"),
        ("side-3/chain/above/end", "5200"),
        ("side-3/chain/below/start", "0"),
        ("side-3/chain/below/j9/top", "5050"),
        ("side-4/chain/above/start", "0"),
        ("side-4/chain/above/j7/to-end/back", "864"),
        ("side-4/chain/above/j7/to-start/back", "964"),
        ("side-4/chain/above/end", "5200"),
    ];
    let before = sheet(&part, Paper::A4);
    assert_eq!(lengths(&before), expected);

    // The birdsmouth 300 further, the timber 400 longer, another number: only the values change.
    let mut other = rafter(5600.0, 1200.0);
    other.part_number = "27".to_owned();
    let other = sheet(&other, Paper::A4);
    let keys = |sheet: &Sheet| -> Vec<String> {
        let things = sheet.things.iter();
        things.map(|own| own.key.clone()).collect()
    };
    assert_eq!(keys(&other), keys(&before));
    let seat = lengths(&other)
        .into_iter()
        .find(|own| own.0.ends_with("/j7/to-end.to-start"));
    assert_eq!(
        seat,
        Some(("side-1/chain/below/j7/to-end.to-start", "1200"))
    );

    // Turned end for end the front is the back and the start is the end. The joints keep their names.
    let turned = sheet(&turned(&part), Paper::A4);
    let swap = |key: &str| {
        let pairs = [
            ("side-1", "side-3"),
            ("start", "end"),
            ("front", "back"),
            ("above", "below"),
        ];
        let other = |step: &str| {
            let pair = pairs.iter().find(|pair| pair.0 == step || pair.1 == step);
            let other = pair.map(|pair| if pair.0 == step { pair.1 } else { pair.0 });
            other.unwrap_or(step).to_owned()
        };
        let steps = key.split('/').map(|step| {
            // The words for the faces go by the ends of the timber too.
            let words = step.split('.').map(|word| match word.strip_prefix("to-") {
                Some(side) => format!("to-{}", other(side)),
                None => other(word),
            });
            let mut words: Vec<String> = words.collect();
            words.sort();
            words.join(".")
        });
        steps.collect::<Vec<_>>().join("/")
    };
    let all: Vec<&str> = turned.things.iter().flat_map(|own| own.keys()).collect();
    let is_level = |key: &str| key.starts_with("side-1/") || key.starts_with("side-3/");
    // Every line begins with 0 at the left, whichever end that is.
    let own = lengths(&before).into_iter();
    for (key, value) in own.filter(|(key, value)| is_level(key) && *value != "0") {
        assert!(
            all.contains(&swap(key).as_str()),
            "{key} at {value}: {:#?}",
            lengths(&turned)
        );
    }
}

/// The same part the other way round: what was at its end is at its start.
fn turned(part: &PartRow) -> PartRow {
    let Blank::Rect { length, width, .. } = part.blank else {
        unreachable!("a beam");
    };
    let point = |p: DVec3| DVec3::new(length - p.x, width - p.y, p.z);
    let way = |v: DVec3| DVec3::new(-v.x, -v.y, v.z);
    let mut other = part.clone();
    for at in &mut other.mesh.positions {
        *at = point(*at);
    }
    for normal in &mut other.mesh.normals {
        *normal = way(*normal);
    }
    for at in other.mesh.edges.iter_mut().flatten() {
        *at = point(*at);
    }
    for feature in &mut other.features {
        *feature = match &*feature {
            Feature::EndCut(plane) => {
                Feature::EndCut(Plane::new(point(plane.origin()), way(plane.normal())).unwrap())
            }
            Feature::Removed(Shape::Block { frame, size }) => {
                let (x, y) = (way(frame.x()), way(frame.y()));
                let frame = Frame::new(point(frame.origin()), x, y).unwrap();
                Feature::Removed(Shape::block(frame, *size).unwrap())
            }
            other => unreachable!("{other:?}"),
        };
    }
    other
}

/// What of a sheet does not belong to a thing with one of these keys, or to what is within it, as text.
fn without(sheet: &Sheet, keys: &[&str]) -> Vec<String> {
    let is_left = |thing: Option<u32>| {
        let own = thing.map(|own| &sheet.things[own as usize].key);
        !own.is_some_and(|own| keys.iter().any(|key| own.starts_with(key)))
    };
    let lines = sheet.lines.iter().filter(|line| is_left(line.thing));
    let lines = lines.map(|line| format!("{:?} {:.6?}", line.kind, line.points));
    let texts = sheet.texts.iter().filter(|text| is_left(text.thing));
    let texts = texts.map(|text| format!("{} {:.6?}", text.content, text.at));
    let fills = sheet.fills.iter().filter(|fill| is_left(fill.thing));
    let mut all: Vec<String> = lines.chain(texts).collect();
    all.extend(fills.map(|fill| format!("{:.6?}", fill.points)));
    all.sort();
    all
}

#[test]
fn a_sheet_that_somebody_arranged_changes_only_where_it_was_touched() {
    let settings = SheetSettings::default();
    let seen = |part: PartRow| SeenPart::new(Arc::new(part), Language::English).unwrap();
    // 9000 long, so that the wood between the cuts is shortened.
    let part = seen(rafter(9000.0, 900.0));
    let before = part.sheet(&settings).unwrap();
    let own = before.part.clone().unwrap();
    let draw = |changes: &[ByHand]| part.arranged(&settings, &own, changes).unwrap();
    let again = draw(&[]);
    assert_eq!(without(&again, &[]), without(&before, &[]));
    assert!(again.clashes.is_empty() && again.opened.is_empty());

    // The dimension line under the front goes down by 10. Of its values the 864 is taken out.
    let (chain, value) = ("side-1/chain/below", "side-1/chain/below/j7/to-end/under");
    let changes = [
        ByHand {
            key: chain.to_owned(),
            by: DVec2::new(3.0, -10.0),
            ..ByHand::default()
        },
        ByHand {
            key: value.to_owned(),
            is_hidden: true,
            ..ByHand::default()
        },
    ];
    let changed = draw(&changes);
    assert_eq!(without(&changed, &[chain]), without(&before, &[chain]));
    let written = |sheet: &Sheet| -> Vec<(String, DVec2)> {
        let own = |text: &&Text| {
            let thing = text.thing.map(|own| &sheet.things[own as usize].key);
            thing.is_some_and(|key| key.starts_with(chain))
        };
        let texts = sheet.texts.iter().filter(own);
        texts.map(|text| (text.content.clone(), text.at)).collect()
    };
    let mut expected = written(&before);
    expected.retain(|(text, _)| text != "864");
    assert_eq!(expected.len() + 1, written(&before).len());
    // A level line moves only up and down.
    expected.iter_mut().for_each(|(_, at)| at.y -= 10.0);
    assert_eq!(written(&changed), expected);
}

/// Between the sides of a part there are a few millimetres, into which the lines of a break and axes reach.
#[test]
fn sides_that_were_put_over_each_other_are_told() {
    let settings = SheetSettings::default();
    let part = Arc::new(plain(5600.0, 120.0, 160.0));
    let seen = SeenPart::new(part, Language::English).unwrap();
    let own = seen.sheet(&settings).unwrap().part.unwrap();
    for (up, expected) in [
        (0.0, vec![]),
        (3.0, vec![]),
        (10.0, vec![Clash::Overlap(2, 3)]),
    ] {
        let mut own = own.clone();
        let mut views = own.sheet.views.iter_mut();
        views.find(|view| view.key == "side-4").unwrap().at.y += up;
        let sheet = seen.arranged(&settings, &own, &[]).unwrap();
        assert_eq!(sheet.clashes, expected, "{up}");
    }
}

/// The arrangement of a rafter of 9000 stays while the rafter changes.
#[test]
fn a_kept_sheet_hides_nothing_that_is_new() {
    let settings = SheetSettings::default();
    let seen = |part: PartRow| SeenPart::new(Arc::new(part), Language::English).unwrap();
    let before = seen(rafter(9000.0, 900.0)).sheet(&settings).unwrap();
    let own = before.part.clone().unwrap();
    let [(from, to)] = own.breaks[..] else {
        panic!("one break behind the birdsmouth, not {:?}", own.breaks);
    };
    let front = |sheet: &Sheet| {
        let view = sheet.views.iter().find(|view| view.key == "side-1");
        view.unwrap().clone()
    };
    // As wide as an A4 sheet allows: 297 less two borders of 10, 1 on both sides, 29.4 for the names and 7 on the right.
    let is_as_wide = |sheet: &Sheet| {
        let view = front(sheet);
        (view.high.x - view.low.x - 238.6).abs() < 1e-3 && view.low.x == front(&before).low.x
    };
    assert!(is_as_wide(&before));
    // The birdsmouth moves into the middle of what was left out: the break becomes two, 7 mm of paper from the cut at least,
    // and the picture keeps its width.
    let middle = f64::midpoint(from, to).round();
    let moved = seen(rafter(9000.0, middle));
    let sheet = moved.arranged(&settings, &own, &[]).unwrap();
    assert!(sheet.opened.is_empty() && is_as_wide(&sheet));
    assert_eq!(sheet.scale, before.scale);
    assert_eq!(sheet.part.as_ref(), Some(&own));
    for along in [middle - 36.0, middle, middle + 64.0] {
        assert!(has(&sheet, &format!("{along}")), "{along}");
    }
    let beside = 7.0 * sheet.scale - 1e-6;
    let pieces = front(&sheet).pieces;
    let has_cut = |piece: &frato_drawing::ViewPiece| {
        piece.from <= middle - 36.0 - beside && middle + 64.0 + beside <= piece.to
    };
    assert!(
        pieces.len() == 3 && pieces.iter().any(has_cut),
        "{pieces:?}"
    );

    // 200 more at the start: on the axis of the timber the birdsmouth and the break are where they were.
    let mut longer = rafter(9200.0, 1100.0);
    longer.begins = -200.0;
    let sheet = seen(longer).arranged(&settings, &own, &[]).unwrap();
    assert!(sheet.opened.is_empty() && is_as_wide(&sheet));
    assert_eq!(sheet.part.as_ref(), Some(&own));
    assert!(has(&sheet, "1100") && sheet.views[0].origin.x == -200.0);

    // Without a place for the underside the sheet says what it lacks.
    let mut three = own.clone();
    three.sheet.views.retain(|view| view.key != "side-4");
    let part = seen(rafter(9000.0, 900.0));
    let sheet = part.arranged(&settings, &three, &[]).unwrap();
    assert_eq!(sheet.unplaced, ["side-4"]);
    assert_eq!(sheet.omitted, before.omitted + 1);
    assert!(
        sheet
            .things
            .iter()
            .all(|thing| !thing.key.starts_with("side-4"))
    );

    type Spoil = fn(&mut PartArrangement);
    let hostile: [Spoil; 5] = [
        |own| own.sheet.scale = f64::NAN,
        |own| own.sheet.views[0].at.x = f64::INFINITY,
        |own| own.picture.x = -1.0,
        |own| own.breaks = vec![(500.0, 400.0)],
        |own| own.breaks = vec![(0.0, 1.0); 5000],
    ];
    for (index, spoil) in hostile.iter().enumerate() {
        let mut own = own.clone();
        spoil(&mut own);
        let refused = part.arranged(&settings, &own, &[]);
        assert!(matches!(refused, Err(DrawingError::BadPlan(_))), "{index}");
    }
    for by in [DVec2::new(f64::NAN, 5.0), DVec2::new(5.0, f64::NAN)] {
        let change = ByHand {
            key: "side-1/name".to_owned(),
            by,
            ..ByHand::default()
        };
        let refused = part.arranged(&settings, &own, &[change]);
        assert!(matches!(refused, Err(DrawingError::BadPlan(_))), "{by}");
    }
}

/// 60 long and 20 wide, its middle 500 from the end and 50 high, its half round ends in eight strokes for a quarter.
#[test]
fn a_slotted_hole_is_not_dimensioned_at_every_stroke() {
    let ends = [(20.0, -90.0_f64), (-20.0, 90.0)];
    let outline = ends.into_iter().flat_map(|(middle, first)| {
        (0..=16).map(move |stroke| {
            let angle = (first + 180.0 * f64::from(stroke) / 16.0).to_radians();
            DVec2::new(middle, 0.0) + DVec2::from_angle(angle) * 10.0
        })
    });
    let outline: Vec<DVec2> = outline.collect();
    for (way, expected) in [
        (DVec2::X, vec!["470", "480", "520", "530"]),
        (DVec2::Y, vec!["490", "500", "510"]),
    ] {
        let at = DVec2::new(500.0, 50.0);
        let mouth = outline.iter().map(|p| at + way.rotate(*p)).collect();
        let mesh = prism(
            &rectangle(DVec2::ZERO, DVec2::new(1000.0, 100.0)),
            &[Hole::new(mouth)],
            |p| p.extend(0.0),
            DVec3::Z * 100.0,
        );
        let frame = Frame::new(at.extend(-10.0), way.extend(0.0), way.perp().extend(0.0));
        let region = Region::new(outline.clone(), Vec::new()).unwrap();
        let hole = Cut::Remove(Shape::prism(frame.unwrap(), region, 120.0).unwrap());
        let blank = beam(1000.0, 100.0, 100.0);
        let features = made_by(&blank, &[hole]);
        let sheet = sheet(&row("Balken", "1", blank, mesh, features), Paper::A4);
        // Along the beam, where the hole is.
        let is_there = |text: &str| {
            text.parse::<f64>()
                .is_ok_and(|at| (400.0..600.0).contains(&at))
        };
        let texts = sheet.texts.iter().map(|text| text.content.as_str());
        let mut found: Vec<&str> = texts.filter(|text| is_there(text)).collect();
        found.sort_unstable();
        found.dedup();
        assert_eq!(found, expected);
        assert!(
            !sheet
                .texts
                .iter()
                .any(|t| t.content.contains("without room"))
        );
    }
}

#[test]
fn a_notch_between_planes_is_dimensioned_by_its_corners() {
    // Taken out from below: 1000 to 1120, deepest at 1090 with 40; the body goes on under the beam.
    let sides = [
        Plane::new(DVec3::X * 1000.0, DVec3::new(40.0, 0.0, -90.0)).unwrap(),
        Plane::new(DVec3::X * 1120.0, DVec3::new(-40.0, 0.0, -30.0)).unwrap(),
    ];
    let mut gone = Convex::block(DVec3::splat(-500.0), DVec3::splat(3500.0)).unwrap();
    for side in &sides {
        gone = gone.in_front(side).unwrap();
    }
    let shape = Shape::Body {
        frame: Frame::WORLD,
        brep: SharedBrep::new(gone.brep().unwrap()).unwrap(),
    };
    let outline = [
        (0.0, 0.0),
        (1000.0, 0.0),
        (1090.0, 40.0),
        (1120.0, 0.0),
        (3000.0, 0.0),
        (3000.0, 200.0),
        (0.0, 200.0),
    ];
    let cuts = [Cut::Remove(shape)];
    let sheet = sheet(
        &profile(beam(3000.0, 80.0, 200.0), &outline, &[], &cuts),
        Paper::A3,
    );
    for number in ["1000", "1090", "1120", "40"] {
        assert!(has(&sheet, number), "{number}");
    }
}

#[test]
fn a_round_post_has_its_outline_and_the_depth_of_its_notch() {
    let ring = circle(DVec3::new(0.0, 90.0, 90.0), DVec3::X, 90.0);
    let at = |points: &[DVec3], x: f64| points.iter().map(|p| p.with_x(x)).collect::<Vec<_>>();
    let blank = Blank::Round {
        length: 1000.0,
        diameter: 180.0,
    };
    let mut solid = Solid::default();
    solid.face(vec![reversed(at(&ring, 0.0))]);
    solid.face(vec![at(&ring, 1000.0)]);
    let near = reversed(at(&ring, 0.0));
    solid.walls(&near, &at(&near, 1000.0), true);
    let plain = row("Stütze", "6", blank.clone(), solid.mesh(), Vec::new());
    // Upper and lower line of all four sides, 180 apart at 1:10, although the solid has no edge
    // there.
    let views = views(&sheet(&plain, Paper::A4));
    assert_eq!(views.len(), 4);
    for (low, high) in views {
        assert!((high - low - DVec2::new(100.0, 18.0)).length() < 1e-6);
    }
    // The upper half is gone from 400 to 600. The corners of the notch lie on the round.
    let upper = &ring[..=16];
    assert!((upper[0].z - 90.0).abs() < 1e-9 && (upper[16].z - 90.0).abs() < 1e-9);
    let mut solid = Solid::default();
    solid.face(vec![reversed(at(&ring, 0.0))]);
    solid.face(vec![at(&ring, 1000.0)]);
    for (i, p) in ring.iter().enumerate() {
        let q = ring[(i + 1) % ring.len()];
        for (from, to) in [(0.0, 400.0), (400.0, 600.0), (600.0, 1000.0)] {
            if i >= 16 || from != 400.0 {
                solid.face(vec![vec![
                    q.with_x(from),
                    q.with_x(to),
                    p.with_x(to),
                    p.with_x(from),
                ]]);
            }
        }
    }
    solid.face(vec![at(upper, 400.0)]);
    solid.face(vec![reversed(at(upper, 600.0))]);
    let floor = rectangle(DVec2::new(400.0, 0.0), DVec2::new(600.0, 180.0));
    solid.face(vec![floor.iter().map(|p| p.extend(90.0)).collect()]);
    let cut = block((400.0, -10.0, 90.0), (600.0, 190.0, 190.0));
    let features = made_by(&blank, &[cut]);
    let sheet = sheet(
        &row("Stütze", "7", blank, solid.mesh(), features),
        Paper::A4,
    );
    for text in ["400", "600", "90"] {
        assert!(has(&sheet, text), "{text} is missing");
    }
}

#[test]
fn texts_never_touch_each_other() {
    // The mesh stays without holes: the dimensions come from the features alone.
    let bored = |count: u32| {
        let mut part = plain(5000.0, 100.0, 200.0);
        part.features = (0..count)
            .map(|i| Feature::Bore {
                point: DVec3::new(
                    40.0 + 4900.0 * f64::from(i) / f64::from(count),
                    0.0,
                    30.0 + 35.0 * f64::from(i % 5),
                ),
                direction: DVec3::Y,
                diameter: 8.0 + 2.0 * f64::from(i % 3),
                depth: (i % 2 == 0).then_some(60.0),
            })
            .collect();
        part
    };
    // Four holes find room for everything, seven hundred cannot.
    for (count, paper, complete) in [
        (4, Paper::A4, Some(true)),
        (60, Paper::A4, None),
        (60, Paper::A3, None),
        (700, Paper::A4, Some(false)),
    ] {
        let sheet = sheet(&bored(count), paper);
        for (index, a) in sheet.texts.iter().enumerate() {
            let (low, high) = a.bounds();
            let inside =
                low.cmpge(DVec2::splat(10.0)).all() && high.cmple(paper.size() - 10.0).all();
            assert!(inside, "{} leaves the frame", a.content);
            for b in &sheet.texts[index + 1..] {
                let (other_low, other_high) = b.bounds();
                let apart = low.cmpge(other_high).any() || high.cmple(other_low).any();
                assert!(apart, "{count}: {} touches {}", a.content, b.content);
            }
        }
        // What found no room is counted and said on the sheet.
        assert!(complete.is_none_or(|all| all == (sheet.omitted == 0)));
        let note = format!("{} dimensions", sheet.omitted);
        let noted = |t: &Text| t.content.starts_with(&note);
        assert_eq!(sheet.texts.iter().any(noted), sheet.omitted > 0);
    }
    // In a row of 700 equal holes only running dimensions get lost. Those that are left and those
    // that are counted make 700 holes and the right end; the start has a circle instead of a tick.
    let mut row = bored(700);
    for feature in &mut row.features {
        if let Feature::Bore {
            point,
            diameter,
            depth,
            ..
        } = feature
        {
            (point.z, *diameter, *depth) = (150.0, 8.0, Some(60.0));
        }
    }
    let sheet = sheet(&row, Paper::A4);
    let ticks = ticks(&sheet);
    let on_one_line = |y: f64| {
        ticks
            .iter()
            .filter(|tick| (tick.y - y).abs() < 1e-6)
            .count()
    };
    let left = ticks.iter().map(|tick| on_one_line(tick.y)).max().unwrap();
    assert_eq!(left + sheet.omitted, 701);
}

/// Four groups of ten blind holes on each long side of a hip rafter, close together as the corners of its notches
/// are, half of them near each edge and none opposite another. So every side has two chains, and the five numbers
/// of a group only stand beside each other in two rows of upright ones, 7 mm each: with the lines all eight chains
/// are higher than A4 at any scale. The sheet is drawn all the same and says how many dimensions it leaves out.
#[test]
fn a_part_with_too_many_dimensions_still_gets_its_sheet() {
    let mut part = plain(7600.0, 120.0, 240.0);
    let sides = [
        (DVec3::Y, 240.0, DVec3::ZERO, DVec3::Z),
        (DVec3::NEG_Y, 240.0, DVec3::Y * 120.0, DVec3::Z),
        (DVec3::Z, 120.0, DVec3::ZERO, DVec3::Y),
        (DVec3::NEG_Z, 120.0, DVec3::Z * 240.0, DVec3::Y),
    ];
    for (n, (direction, width, face, across)) in (0..).zip(sides) {
        part.features.extend((0..40).map(|i| Feature::Bore {
            point: DVec3::X
                * (1000.3
                    + 1700.0 * f64::from(i / 10)
                    + 8.0 * f64::from(i % 10)
                    + 37.1 * f64::from(n))
                + face
                + across * (width * if i % 2 == 0 { 0.2 } else { 0.8 }),
            direction,
            diameter: 12.0,
            depth: Some(60.0),
        }));
    }
    let sheet = sheet(&part, Paper::A4);
    assert!(sheet.omitted > 0);
    let note = format!("{} dimensions without room", sheet.omitted);
    assert!(sheet.texts.iter().any(|t| t.content.starts_with(&note)));
    // Every side keeps some.
    let views = views(&sheet);
    assert_eq!(views.len(), 4);
}

#[test]
fn end_cuts_show_the_angle_to_draw_on_each_side() {
    let across = |plane: (f64, f64, f64), length: f64, sides: [(f64, f64); 4]| {
        // Where the plane through the lower corner of the front meets the long edges.
        sides.map(|(y, z)| DVec3::new(length - (plane.1 * y + plane.2 * z) / plane.0, y, z))
    };
    // A hip cut: the front shows atan(1 / 0.6), the top atan(1 / 0.45).
    let normal = (1.0, 0.45, 0.6);
    let edges = [(0.0, 0.0), (120.0, 0.0), (120.0, 240.0), (0.0, 240.0)];
    let near = edges.map(|(y, z)| DVec3::new(0.0, y, z)).to_vec();
    let far = across(normal, 3000.0, edges).to_vec();
    let mut solid = Solid::default();
    solid.face(vec![far.clone()]);
    solid.face(vec![reversed(near.clone())]);
    solid.walls(&reversed(near), &reversed(far), false);
    let blank = beam(3000.0, 120.0, 240.0);
    let cut = trim((3000.0, 0.0, 0.0), normal);
    let features = made_by(&blank, std::slice::from_ref(&cut));
    let hip = row("Gratsparren", "3", blank, solid.mesh(), features);
    // A round post has no edges to measure at, only its outermost places.
    let rim = circle(DVec3::new(0.0, 90.0, 90.0), DVec3::X, 90.0);
    let far: Vec<DVec3> = rim.iter().map(|p| p.with_x(3000.0 - 0.6 * p.z)).collect();
    let mut solid = Solid::default();
    solid.face(vec![far.clone()]);
    solid.face(vec![reversed(rim.clone())]);
    solid.walls(&reversed(rim), &reversed(far), true);
    let blank = Blank::Round {
        length: 3000.0,
        diameter: 180.0,
    };
    let cut = trim((3000.0, 0.0, 0.0), (1.0, 0.0, 0.6));
    let features = made_by(&blank, &[cut]);
    let post = row("Stütze", "4", blank, solid.mesh(), features);
    // 3000 less 0.6 * 240, 0.45 * 120 and both; less 0.6 * 180.
    for (part, angles, lengths) in [
        (hip, vec!["59°", "65.8°"], vec!["2856", "2946", "2802"]),
        (post, vec!["59°"], vec!["2892"]),
    ] {
        let sheet = sheet(&part, Paper::A4);
        for text in angles.iter().chain(&lengths) {
            assert!(has(&sheet, text), "{}: no {text}", part.name);
        }
        assert_eq!(sheet.omitted, 0);
        // Only the end that is not square has a view of its own.
        assert!(has(&sheet, "Right end") && !has(&sheet, "Left end"));
    }
}

/// A steep plumb cut and a flatter one through the same upper edge: the flatter one takes nothing more,
/// so its angle is not on the part and not on the sheet, whichever of them was made first.
#[test]
fn a_cut_that_another_one_covers_gives_no_angle() {
    // 200 high, seen from below: 1000 - 200 tan 60 and 1000 - 200 tan 45 along the lower edge.
    let outline = [(0.0, 0.0), (653.59, 0.0), (1000.0, 200.0), (0.0, 200.0)];
    let plumb = trim(
        (1000.0, 0.0, 200.0),
        (1.0, 0.0, -(60.0_f64.to_radians().tan())),
    );
    let mitre = trim((1000.0, 0.0, 200.0), (1.0, 0.0, -1.0));
    for cuts in [[plumb.clone(), mitre.clone()], [mitre, plumb]] {
        let part = profile(beam(1000.0, 80.0, 200.0), &outline, &[], &cuts);
        let sheet = sheet(&part, Paper::A4);
        assert!(has(&sheet, "30°") && !has(&sheet, "45°"));
    }
}

/// A beam 120 by 240 over the corner of two plates that lie at 45 degrees below it: at its sides the
/// notch is as deep as given, in the middle 60 further along it has all its depth.
#[test]
fn a_notch_that_is_deepest_inside_says_so() {
    // Taken out from below: 40 at both sides and 60 in the middle, with a ridge along Y = 60. The top is bevelled
    // over the whole width from 240 down to 220, so 230 high in the middle: 170 are left there.
    let section = [(0.0, 40.0), (60.0, 60.0), (120.0, 40.0)];
    let (from, to) = (1000.0, 1100.0);
    let point = |x: f64, (y, z): (f64, f64)| DVec3::new(x, y, z);
    let whole = [(0.0, 0.0), (120.0, 0.0), (120.0, 220.0), (0.0, 240.0)];
    let mut solid = Solid::default();
    let ring = |x: f64, outline: &[(f64, f64)]| -> Vec<DVec3> {
        outline.iter().map(|at| point(x, *at)).collect()
    };
    solid.face(vec![reversed(ring(0.0, &whole))]);
    solid.face(vec![ring(3000.0, &whole)]);
    // Beside the notch two faces, above it the bevels and the sides go through.
    let step = [
        (0.0, 0.0),
        (120.0, 0.0),
        (120.0, 40.0),
        (60.0, 60.0),
        (0.0, 40.0),
    ];
    solid.face(vec![ring(from, &step)]);
    solid.face(vec![reversed(ring(to, &step))]);
    let long = |a: (f64, f64), b: (f64, f64), x: (f64, f64)| {
        vec![point(x.0, a), point(x.0, b), point(x.1, b), point(x.1, a)]
    };
    let all = (0.0, 3000.0);
    solid.face(vec![reversed(long(whole[0], whole[1], (0.0, from)))]);
    solid.face(vec![reversed(long(whole[0], whole[1], (to, 3000.0)))]);
    solid.face(vec![reversed(long(section[0], section[1], (from, to)))]);
    solid.face(vec![reversed(long(section[1], section[2], (from, to)))]);
    solid.face(vec![reversed(long(whole[2], whole[3], all))]);
    for (y, top, turned) in [(0.0, 240.0, false), (120.0, 220.0, true)] {
        let side = vec![
            point(0.0, (y, 0.0)),
            point(from, (y, 0.0)),
            point(from, (y, 40.0)),
            point(to, (y, 40.0)),
            point(to, (y, 0.0)),
            point(3000.0, (y, 0.0)),
            point(3000.0, (y, top)),
            point(0.0, (y, top)),
        ];
        solid.face(vec![if turned { reversed(side) } else { side }]);
    }
    let region =
        |half: [(f64, f64); 4]| Region::new(half.map(DVec2::from).to_vec(), Vec::new()).unwrap();
    // Two bodies that meet in the middle, each with one of the slopes.
    let frame = Frame::new(DVec3::X * from, DVec3::Y, DVec3::Z).unwrap();
    let halves = [
        [(0.0, -50.0), (60.0, -50.0), (60.0, 60.0), (0.0, 40.0)],
        [(60.0, -50.0), (120.0, -50.0), (120.0, 40.0), (60.0, 60.0)],
    ];
    let mut cuts = halves
        .map(|half| Cut::Remove(Shape::prism(frame, region(half), to - from).unwrap()))
        .to_vec();
    cuts.push(trim((0.0, 0.0, 240.0), (0.0, 20.0, 120.0)));
    let blank = beam(3000.0, 120.0, 240.0);
    let features = made_by(&blank, &cuts);
    let part = row("Gratsparren", "1", blank, solid.mesh(), features);
    let sheet = sheet(&part, Paper::A3);
    assert!(has(&sheet, "40"), "the depth at the side");
    assert!(has(&sheet, "greatest depth 60, wood left 170"));
}

#[test]
fn a_mortise_in_line_with_a_tenon_keeps_its_own_dimensions() {
    // The cheeks of the tenon and the walls of the mortise lie in the same planes, 30 and 50 from
    // the front. The mortise once took the tenon's corners for its own and lost its heights.
    let level = |z: f64| -> Vec<DVec3> {
        [
            (0.0, 30.0),
            (40.0, 30.0),
            (40.0, 0.0),
            (700.0, 0.0),
            (700.0, 80.0),
            (40.0, 80.0),
            (40.0, 50.0),
            (0.0, 50.0),
        ]
        .map(|(x, y)| DVec3::new(x, y, z))
        .to_vec()
    };
    let mouth = |z: f64| -> Vec<DVec3> {
        let corners = rectangle(DVec2::new(400.0, 30.0), DVec2::new(500.0, 50.0));
        corners.iter().map(|p| p.extend(z)).collect()
    };
    let mut solid = Solid::default();
    solid.face(vec![level(120.0), reversed(mouth(120.0))]);
    solid.face(vec![reversed(level(0.0))]);
    solid.walls(&reversed(level(0.0)), &reversed(level(120.0)), false);
    solid.walls(&mouth(85.0), &mouth(120.0), false);
    solid.face(vec![mouth(85.0)]);
    let blank = beam(700.0, 80.0, 120.0);
    let cuts = [
        block((-10.0, -10.0, -10.0), (40.0, 30.0, 130.0)),
        block((-10.0, 50.0, -10.0), (40.0, 90.0, 130.0)),
        block((400.0, 30.0, 85.0), (500.0, 50.0, 130.0)),
    ];
    let features = made_by(&blank, &cuts);
    let sheet = sheet(&row("Säule", "5", blank, solid.mesh(), features), Paper::A4);
    assert!(has(&sheet, "35 deep"));
    for text in ["30", "50"] {
        let shown = |above: bool| {
            let there = |t: &&Text| t.content == text && (t.at.y > STRIP) == above;
            sheet.texts.iter().filter(there).count()
        };
        // Once beside the mortise, once in the view of the end with the tenon.
        assert_eq!((shown(true), shown(false)), (1, 1), "{text}");
    }
}

/// A mortise with a level floor and one slanting end. `tool` is the side view of what cuts it, `seen` what the wood shows of it
/// from one end of the mouth to the other: first along the beam, then down from the top.
fn slanting(tool: [[f64; 2]; 4], seen: [[f64; 2]; 4]) -> PartRow {
    let put = |[at, deep]: [f64; 2], aside: f64| DVec3::new(at, 30.0 + aside, 120.0 - deep);
    let level = |z: f64| {
        let corners = rectangle(DVec2::ZERO, DVec2::new(700.0, 80.0));
        corners.iter().map(|p| p.extend(z)).collect::<Vec<_>>()
    };
    let [first, _, _, last] = seen;
    let mouth = [
        put(first, 0.0),
        put(last, 0.0),
        put(last, 20.0),
        put(first, 20.0),
    ];
    let mut solid = Solid::default();
    solid.face(vec![level(120.0), reversed(mouth.to_vec())]);
    solid.face(vec![reversed(level(0.0))]);
    solid.walls(&reversed(level(0.0)), &reversed(level(120.0)), false);
    for pair in seen.windows(2) {
        let [a, b] = [pair[0], pair[1]];
        solid.face(vec![vec![
            put(a, 0.0),
            put(b, 0.0),
            put(b, 20.0),
            put(a, 20.0),
        ]]);
    }
    let side = |aside: f64| seen.iter().map(|at| put(*at, aside)).collect::<Vec<_>>();
    solid.face(vec![reversed(side(0.0))]);
    solid.face(vec![side(20.0)]);

    let frame = Frame::new(put([0.0, 0.0], 20.0), DVec3::X, DVec3::Z).unwrap();
    let corners = tool.map(|[at, deep]| DVec2::new(at, -deep)).to_vec();
    let region = Region::new(corners, Vec::new()).unwrap();
    let blank = beam(700.0, 80.0, 120.0);
    let cut = Cut::Remove(Shape::prism(frame, region, 20.0).unwrap());
    let features = made_by(&blank, &[cut]);
    row("Pfosten", "7", blank, solid.mesh(), features)
}

/// At 45 degrees a tenon 90 wide is 90 √2 = 127.3 at the shoulder. With a level floor 50 down it loses 50 at the heel.
#[test]
fn a_level_mortise_says_how_its_ends_slant() {
    let part = slanting(
        [
            [290.0, -10.0],
            [350.0, 50.0],
            [427.279, 50.0],
            [427.279, -10.0],
        ],
        [[300.0, 0.0], [350.0, 50.0], [427.279, 50.0], [427.279, 0.0]],
    );
    for (language, text) in [
        (
            Language::English,
            "50 deep, ends 45° and 90°, 77.3 long at the bottom",
        ),
        (
            Language::German,
            "50 tief, Enden 45° und 90°, unten 77,3 lang",
        ),
    ] {
        let settings = SheetSettings {
            language,
            ..SheetSettings::default()
        };
        let sheet = part_sheet(&part, &settings).unwrap();
        let texts: Vec<_> = sheet.texts.iter().map(|text| &text.content).collect();
        assert!(has(&sheet, text), "no {text} in {texts:?}");
    }
}

#[test]
fn drills_become_holes_that_start_at_the_wood() {
    let blank = beam(1000.0, 60.0, 100.0);
    let round = Blank::Round {
        length: 1000.0,
        diameter: 100.0,
    };
    // Tools start and end outside the wood; depths count from the surface.
    for (blank, tool, point, direction, depth) in [
        // Through, drilled from the back: shown from the front.
        (
            &blank,
            drill((300.0, 90.0, 40.0), DVec3::NEG_Y, 20.0, 120.0),
            (300.0, 0.0, 40.0),
            DVec3::Y,
            None,
        ),
        (
            &blank,
            drill((300.0, 30.0, 110.0), DVec3::NEG_Z, 20.0, 45.0),
            (300.0, 30.0, 100.0),
            DVec3::NEG_Z,
            Some(35.0),
        ),
        // The tool points out of the wood instead of into it.
        (
            &blank,
            drill((300.0, 30.0, 65.0), DVec3::Z, 20.0, 45.0),
            (300.0, 30.0, 100.0),
            DVec3::NEG_Z,
            Some(35.0),
        ),
        (
            &blank,
            drill((-10.0, 30.0, 50.0), DVec3::X, 20.0, 90.0),
            (0.0, 30.0, 50.0),
            DVec3::X,
            Some(80.0),
        ),
        // 30 beside the axis of a round post with radius 50 the wood starts 10 deeper.
        (
            &round,
            drill((300.0, -10.0, 80.0), DVec3::Y, 20.0, 60.0),
            (300.0, 10.0, 80.0),
            DVec3::Y,
            Some(40.0),
        ),
    ] {
        let Some(Feature::Bore {
            point: at,
            direction: into,
            diameter,
            depth: deep,
        }) = made_by(blank, &[tool]).pop()
        else {
            panic!("no hole at {point:?}");
        };
        assert!(at.distance(point.into()) < 1e-9, "{at}");
        assert!(into.distance(direction) < 1e-9 && (diameter - 20.0).abs() < 1e-9);
        assert_eq!(
            deep.map(|d| (d * 1e6).round()),
            depth.map(|d| d * 1e6),
            "{point:?}"
        );
    }
    // The axis passes the wood, so this is a rounded notch.
    let beside = drill((300.0, -10.0, 105.0), DVec3::Y, 40.0, 80.0);
    let notch = made_by(&blank, &[beside]);
    assert!(matches!(notch.as_slice(), [Feature::Removed(_)]));
    // A tenon at the left end lets the wood begin 60 before the origin of the cuts.
    let cuts = |x: f64| {
        [
            trim((x + 700.0, 0.0, 0.0), (1.0, 0.0, 0.5)),
            block((x + 100.0, 20.0, 60.0), (x + 200.0, 40.0, 110.0)),
            drill((x + 300.0, -10.0, 40.0), DVec3::Y, 20.0, 80.0),
        ]
    };
    let moved = Feature::from_cuts(&blank, 60.0, &cuts(0.0)).unwrap();
    assert_eq!(moved, made_by(&blank, &cuts(60.0)));
}

#[test]
fn numbers_follow_the_language() {
    let part = plain(1000.26, 60.0, 100.5);
    for (language, length, height, volume) in [
        (Language::German, "1000,3", "100,5", "0,006 m³"),
        (Language::English, "1000.3", "100.5", "0.006 m³"),
    ] {
        let settings = SheetSettings {
            language,
            ..SheetSettings::default()
        };
        let sheet = part_sheet(&part, &settings).unwrap();
        for text in [length, height, volume, "60"] {
            assert!(has(&sheet, text), "{language:?}: no {text}");
        }
    }
}

#[test]
fn svg_and_dxf_hold_the_same_lines() {
    let outline = [(0.0, 0.0), (1000.0, 0.0), (900.0, 100.0), (0.0, 100.0)];
    let cuts = [
        trim((1000.0, 0.0, 0.0), (1.0, 0.0, 1.0)),
        drill((300.0, -10.0, 70.0), DVec3::Y, 20.0, 80.0),
    ];
    let part = profile(
        beam(1000.0, 60.0, 100.0),
        &outline,
        &[(300.0, 70.0, 20.0)],
        &cuts,
    );
    // A plan with a section has the lines of cut faces and their hatching too.
    let plan = PlanInput {
        parts: solid::building::truss(),
        views: vec![PlanView::section(Direction::Left, DVec3::X * 3000.0, None).unwrap()],
        ..PlanInput::default()
    };
    let plan = plan_sheet(&plan, &SheetSettings::default()).unwrap();
    for sheet in [sheet(&part, Paper::A4), plan] {
        compare_files(&sheet);
    }
}

fn compare_files(sheet: &Sheet) -> [f64; 2] {
    // Class and corners in millimetres of the part, with Y up.
    let mut from_svg: Vec<(String, Vec<[i64; 2]>)> = Vec::new();
    for line in to_svg(sheet).lines().filter(|l| l.starts_with("<path")) {
        let quoted: Vec<&str> = line.split('"').collect();
        if quoted[1] == "FILL" {
            continue;
        }
        let corner = |text: &str| {
            let at: Vec<f64> = text.split(' ').map(|v| v.parse().unwrap()).collect();
            [at[0], sheet.size.y - at[1]].map(|v| (v * sheet.scale * 10.0).round() as i64)
        };
        let corners = quoted[3].split(['M', 'L']).skip(1).map(corner).collect();
        from_svg.push((quoted[1].to_owned(), corners));
    }
    let dxf = String::from_utf8_lossy(&to_dxf(sheet)).into_owned();
    let values: Vec<&str> = dxf.lines().map(str::trim).collect();
    let mut from_dxf: Vec<(String, Vec<[i64; 2]>)> = Vec::new();
    let mut layers: Vec<&str> = Vec::new();
    let (mut entity, mut layer) = ("", "");
    let mut x = 0;
    for tag in values.chunks(2) {
        let number = || (tag[1].parse::<f64>().unwrap() * 10.0).round() as i64;
        match tag[0] {
            "0" => entity = tag[1],
            "2" if entity == "LAYER" => layers.push(tag[1]),
            "8" => {
                layer = tag[1];
                assert!(layers.contains(&layer), "{layer} is not declared");
                if matches!(entity, "LINE" | "POLYLINE") {
                    from_dxf.push((layer.to_owned(), Vec::new()));
                }
            }
            "10" | "11" if matches!(entity, "LINE" | "VERTEX") => x = number(),
            "20" | "21" if matches!(entity, "LINE" | "VERTEX") => {
                from_dxf.last_mut().unwrap().1.push([x, number()]);
            }
            _ => {}
        }
    }
    assert!(!layer.is_empty() && from_svg.len() == sheet.lines.len());
    from_svg.sort();
    from_dxf.sort();
    let near = |a: &[i64; 2], b: &[i64; 2]| (a[0] - b[0]).abs() <= 1 && (a[1] - b[1]).abs() <= 1;
    assert_eq!(from_svg.len(), from_dxf.len());
    for (a, b) in from_svg.iter().zip(&from_dxf) {
        assert!(
            a.0 == b.0 && a.1.len() == b.1.len() && a.1.iter().zip(&b.1).all(|(a, b)| near(a, b)),
            "{a:?} is not {b:?}"
        );
    }
    [0, 1].map(|axis| {
        let xs = from_dxf
            .iter()
            .flat_map(|(_, points)| points.iter().map(|p| p[axis]));
        (xs.clone().max().unwrap() - xs.min().unwrap()) as f64 / 10.0
    })
}

#[test]
fn a_ruler_on_the_written_plan() {
    use frato_drawing::SeenPlan;
    use std::io::Read;

    let start = DVec3::new(3400., 700., 2200.);
    let part = solid::building::beam(
        ("1", "Beam"),
        start,
        start + DVec3::new(1000., 80., 160.),
        DVec3::X,
    );
    let input = PlanInput {
        parts: vec![part],
        views: vec![PlanView::new(Direction::Front)],
        ..PlanInput::default()
    };
    let settings = SheetSettings::default();
    let seen = SeenPlan::new(Arc::new(input), settings.language).unwrap();
    for scale in [20., 50.] {
        let mut sheet = seen.at_scale(&settings, scale).unwrap();
        // Keep only the timber outline, not the frame, lettering or dimension arrows.
        sheet.lines.retain(|line| line.kind == LineKind::Edge);
        sheet.fills.clear();
        sheet.texts.clear();
        // DXF is full size. compare_files checks each SVG vertex times scale against DXF.
        assert_eq!(sheet.scale, scale);
        let svg = to_svg(&sheet);
        let (w, h) = (sheet.size.x, sheet.size.y);
        assert!(svg.contains(&format!(
            "width=\"{w}mm\" height=\"{h}mm\" viewBox=\"0 0 {w} {h}\""
        )));
        let dxf = compare_files(&sheet);

        // A single page without pictures: the first compressed stream is the page content.
        let pdf = to_pdf(&[sheet]).unwrap();
        let marker = b"\nstream\n";
        let offset = pdf.windows(marker.len()).position(|w| w == marker).unwrap() + marker.len();
        let mut page = String::new();
        flate2::read::ZlibDecoder::new(&pdf[offset..])
            .read_to_string(&mut page)
            .unwrap();
        for (axis, want) in [1000., 160.].into_iter().enumerate() {
            assert!((dxf[axis] - want).abs() <= 0.1);
            let xs = page
                .lines()
                .filter(|l| l.ends_with(" m") || l.ends_with(" l"))
                .map(|l| {
                    l.split_whitespace()
                        .nth(axis)
                        .unwrap()
                        .parse::<f64>()
                        .unwrap()
                });
            let left = xs.clone().reduce(f64::min).unwrap();
            let right = xs.reduce(f64::max).unwrap();
            // 72 points per inch: a metre occupies 50 or 20 mm on paper.
            let length = (right - left) * 25.4 / 72. * scale;
            assert!((length - want).abs() < 0.1, "{length} at 1:{scale}");
        }
    }
}

#[test]
fn all_sheets_go_into_one_pdf() {
    let sheets = [
        sheet(&plain(1000.0, 60.0, 100.0), Paper::A4),
        sheet(&plain(2000.0, 60.0, 100.0), Paper::A3),
    ];
    let pdf = to_pdf(&sheets).unwrap();
    let text = String::from_utf8_lossy(&pdf);
    // A4 and A3 in points.
    for part in [
        "%PDF-",
        "/Count 2",
        "[0 0 841.8",
        "[0 0 1190.",
        "/FontFile2",
    ] {
        assert!(text.contains(part), "no {part}");
    }
    assert_eq!(pdf, to_pdf(&sheets).unwrap());
    assert_eq!(to_pdf(&[]), Err(DrawingError::NoSheet));
}

#[test]
fn a_sheet_says_what_is_to_be_made_and_what_is_there() {
    // New, existing and demolished; the quantity and the line below it in German.
    let cases = [
        ((2, 0, 0), "2", None),
        ((1, 1, 1), "1", Some("Dazu 1 Bestand, 1 Abbruch")),
        ((0, 3, 0), "3 Bestand", None),
        ((0, 0, 2), "2 Abbruch", None),
        ((0, 1, 2), "1 Bestand", Some("Dazu 2 Abbruch")),
    ];
    for ((new, existing, demolished), own, below) in cases {
        let mut part = plain(1000.0, 60.0, 100.0);
        part.count = new;
        part.old = OldParts {
            existing,
            demolished,
            ..OldParts::default()
        };
        let german = SheetSettings {
            paper: Paper::A4,
            language: Language::German,
            ..SheetSettings::default()
        };
        let sheet = part_sheet(&part, &german).unwrap();
        let place = |text: &str| sheet.texts.iter().find(|one| one.content == text);
        let label = place("Stück").unwrap().at;
        let mut under = sheet.texts.iter().filter(|one| {
            let at = one.at;
            one.content == own && (at.x - label.x).abs() < 1e-9 && at.y < label.y
        });
        let value = under.next().unwrap_or_else(|| panic!("{own}")).at;
        let line = below.map(|below| place(below).unwrap().at);
        assert!(line.is_none_or(|line| line.y < value.y), "{own}");
        let is_said = sheet
            .texts
            .iter()
            .any(|one| one.content.starts_with("Dazu"));
        assert_eq!(is_said, below.is_some(), "{own}");
    }
}

#[test]
fn the_fingerprint_tells_a_changed_part() {
    let mut part = plain(1000.0, 60.0, 100.0);
    let cuts = [
        block((200.0, 20.0, 60.0), (300.0, 60.0, 110.0)),
        drill((500.0, -10.0, 50.0), DVec3::Y, 20.0, 80.0),
    ];
    part.features = made_by(&part.blank, &cuts);
    let before = part.fingerprint();
    assert_eq!(sheet(&part, Paper::A4).fingerprint, before);
    let mut same = part.clone();
    same.features.reverse();
    same.mesh.triangles.reverse();
    assert_eq!(same.fingerprint(), before);
    type Change = (&'static str, fn(&mut PartRow));
    let changes: [Change; 8] = [
        ("name", |p| p.name.push('x')),
        ("count", |p| p.count = 2),
        ("old", |p| p.old.existing = 1),
        ("weight", |p| p.weight = None),
        ("problem", |p| {
            p.problems = vec![["Too deep.".to_owned(), "Zu tief.".to_owned()]];
        }),
        ("length", |p| p.blank = beam(1000.1, 60.0, 100.0)),
        ("depth", |p| {
            let cut = block((200.0, 20.0, 59.9), (300.0, 60.0, 110.0));
            p.features[0] = made_by(&p.blank, &[cut]).remove(0);
        }),
        ("hole", |p| {
            p.features.pop();
        }),
    ];
    for (what, change) in changes {
        let mut other = part.clone();
        change(&mut other);
        assert_ne!(other.fingerprint(), before, "{what}");
    }
}

#[test]
fn broken_parts_are_refused() {
    let bore = |point: DVec3, direction: DVec3, diameter: f64, depth: Option<f64>| Feature::Bore {
        point,
        direction,
        diameter,
        depth,
    };
    let bad = |what: &'static str| DrawingError::BadValue {
        part: "Balken".into(),
        what,
    };
    type Change = Box<dyn Fn(&mut PartRow)>;
    let with = |feature: Feature| -> Change {
        Box::new(move |p: &mut PartRow| p.features.push(feature.clone()))
    };
    let huge = Shape::Block {
        frame: Frame::WORLD,
        size: DVec3::new(1.0, f64::INFINITY, 1.0),
    };
    let cases: Vec<(Change, DrawingError)> = vec![
        (Box::new(|p| p.count = 0), bad("count")),
        (
            Box::new(|p| p.blank = beam(f64::NAN, 60.0, 100.0)),
            bad("blank"),
        ),
        (
            Box::new(|p| p.blank = beam(1000.0, 0.0, 100.0)),
            bad("blank"),
        ),
        (
            Box::new(|p| p.net_volume = f64::INFINITY),
            bad("net volume"),
        ),
        (Box::new(|p| p.weight = Some(-1.0)), bad("weight")),
        (Box::new(|p| p.mesh = Default::default()), bad("mesh")),
        (Box::new(|p| p.mesh.positions[0].x = f64::NAN), bad("mesh")),
        (
            Box::new(|p| p.mesh.edges[0][0].y = f64::INFINITY),
            bad("mesh"),
        ),
        (Box::new(|p| p.mesh.triangles[0][1] = u32::MAX), bad("mesh")),
        (Box::new(|p| p.mesh.triangle_faces.truncate(1)), bad("mesh")),
        // The caller forgot to move the part to the start of its blank.
        (
            Box::new(|p| p.mesh.positions.iter_mut().for_each(|v| v.x -= 60.0)),
            bad("mesh"),
        ),
        (with(bore(DVec3::NAN, DVec3::Y, 10.0, None)), bad("feature")),
        (
            with(bore(DVec3::ZERO, DVec3::ZERO, 10.0, None)),
            bad("feature"),
        ),
        (with(bore(DVec3::ZERO, DVec3::Y, 0.0, None)), bad("feature")),
        (
            with(bore(DVec3::ZERO, DVec3::Y, 10.0, Some(-5.0))),
            bad("feature"),
        ),
        (with(Feature::Removed(huge)), bad("feature")),
        (
            Box::new(|p| {
                let point = Feature::Point {
                    label: String::new(),
                    point: DVec3::ZERO,
                };
                p.features = vec![point; MAX_FEATURES + 1];
            }),
            DrawingError::Limit("features"),
        ),
    ];
    for (index, (change, expected)) in cases.into_iter().enumerate() {
        let mut part = plain(1000.0, 60.0, 100.0);
        change(&mut part);
        let result = part_sheet(&part, &SheetSettings::default());
        assert_eq!(result.unwrap_err(), expected, "case {index}");
    }
    // Longer than any sheet at the smallest scale.
    let long = part_sheet(&plain(1000.0, 60.0, 100_000.0), &SheetSettings::default());
    assert_eq!(long, Err(DrawingError::DoesNotFit));
}

#[test]
fn texts_of_a_dxf_are_in_the_code_page_that_it_names() {
    // By the table of Windows-1252: ü FC, ß DF, ³ B3, × D7, Ø D8, ° B0, – 96, € 80, Ü DC. Other letters
    // have an escape, and so has a text whose bytes would pass for UTF-8, as DC B0 does.
    let cases: [(&str, &[u8]); 5] = [
        (
            "Rückseite, Maß 3 m³ × Ø 5° – 2 €",
            b"R\xFCckseite, Ma\xDF 3 m\xB3 \xD7 \xD8 5\xB0 \x96 2 \x80",
        ),
        ("ü 漢 ♥", b"\xFC \\U+6F22 \\U+2665"),
        ("Ü° 5", b"\\U+00DC\\U+00B0 5"),
        ("50% \\P", b"50%%% \\U+005CP"),
        ("\u{1F600} 1", b"\\U+D83D\\U+DE00 1"),
    ];
    let mut sheet = sheet(&plain(1000.0, 60.0, 100.0), Paper::A4);
    for (text, bytes) in cases {
        sheet.texts.truncate(1);
        sheet.texts[0].content = text.to_owned();
        let dxf = to_dxf(&sheet);
        let value = [b"  1\r\n", bytes, b"\r\n"].concat();
        assert!(dxf.windows(value.len()).any(|part| part == value), "{text}");
        let header = b"$DWGCODEPAGE\r\n  3\r\nANSI_1252\r\n";
        assert!(dxf.windows(header.len()).any(|part| part == header));
        let read = frato_io_dxf::read_dxf(&dxf, &frato_io_dxf::Options::default()).unwrap();
        let mut shapes = read.entities.iter().map(|entity| &entity.shape);
        assert!(
            shapes.any(|shape| matches!(shape, frato_io_dxf::Shape::Text(t) if t.content == text)),
            "{text}"
        );
    }
}

#[test]
fn hostile_texts_break_neither_the_sheet_nor_the_files() {
    let nasty = "</text><script>&\"%%c\\P\r\n  0\r\nEOF\u{0}ü漢".repeat(3000);
    let mut part = plain(1000.0, 60.0, 100.0);
    part.name = nasty.clone();
    part.part_number = nasty.clone();
    part.material = nasty.clone();
    part.features = vec![Feature::Point {
        label: nasty.clone(),
        point: DVec3::new(500.0, 0.0, 50.0),
    }];
    let settings = SheetSettings {
        project: nasty.clone(),
        file: nasty.clone(),
        date: nasty,
        ..SheetSettings::default()
    };
    let sheet = part_sheet(&part, &settings).unwrap();
    for text in &sheet.texts {
        assert!(text.bounds().1.x <= 287.0, "{} is too long", text.content);
    }
    let svg = to_svg(&sheet);
    assert!(!svg.contains("<script") && !svg.contains('\u{0}') && !svg.contains("</text><"));
    let dxf = String::from_utf8_lossy(&to_dxf(&sheet)).into_owned();
    let values: Vec<&str> = dxf.split("\r\n").collect();
    // Every group is a code and a value; a line break in a text would shift them.
    assert!(
        values
            .chunks(2)
            .all(|tag| tag[0].is_empty() || tag[0].trim().parse::<u8>().is_ok())
    );
    assert_eq!(values.iter().filter(|v| **v == "EOF").count(), 1);
    assert!(to_pdf(&[sheet]).is_ok());
}
