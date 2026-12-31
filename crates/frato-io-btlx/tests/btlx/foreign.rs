//! Files as other programs write them, by hand after `docs/specs/btlx.md`: what the export of this program never has.

use std::f64::consts::PI;

use frato_geom::DVec3;
use frato_io_btlx::{BtlxImport, ReadError, ReadPart, read_btlx};
use frato_kernel::Solid;
use frato_timber::{ElementId, Kind, Model, Section, tenon_strokes};

use super::reader::{parse, solids};
use super::{close, solid_of};

const PLACE: &str = r#"<Transformations><Transformation><Position>
    <ReferencePoint X="1000" Y="0" Z="500"/><XVector X="0" Y="1" Z="0"/><YVector X="0" Y="0" Z="1"/>
    </Position></Transformation></Transformations>"#;

fn file(parts: &str) -> String {
    format!(
        r#"<?xml version="1.0"?><BTLx xmlns="https://www.design2machine.com" Version="2.3.1"><FileHistory>
        <InitialExportProgram ProgramName="Other"/></FileHistory><Project Name="p"><Parts>{parts}</Parts></Project></BTLx>"#
    )
}

/// A bar 2000 long, 100 wide and 200 high with these processings.
fn bar(processings: &str) -> String {
    file(&format!(
        r#"<Part Length="2000" Width="100" Height="200" Count="1">{PLACE}
        <Processings>{processings}</Processings></Part>"#
    ))
}

fn read(text: &str) -> BtlxImport {
    read_btlx(text.as_bytes()).unwrap()
}

fn solid(part: &ReadPart) -> Solid {
    let mut model = Model::new();
    let frame = part.frames[0];
    let id: ElementId = model.add_element(part.element(frame).unwrap()).unwrap();
    for joint in part.joints(id, &frame) {
        model.add_joint(joint).unwrap();
    }
    solid_of(&model, id)
}

/// The volume of the first piece of a part, and where its cuts leave it in the world.
fn made(part: &ReadPart) -> (f64, DVec3, DVec3) {
    let solid = solid(part);
    let bounds = solid.bounds().unwrap();
    (solid.volume().unwrap(), bounds.min, bounds.max)
}

const BAR: f64 = 2000.0 * 100.0 * 200.0;

/// Parameters that this program does not write, each with the volume it takes away.
#[test]
fn processings_with_other_parameters_take_the_right_wood() {
    let limits = |open: &str| format!("<MachiningLimits {open}/>");
    let cases = [
        // A rebate at the edge of side 3: 30 deep at 45 degrees, from 500 on for 800.
        (
            "<LongitudinalCut ReferencePlaneID=\"3\"><StartX>500</StartX><StartY>30</StartY>\
             <Inclination>45</Inclination><StartLimited>yes</StartLimited><EndLimited>yes</EndLimited>\
             <Length>800</Length></LongitudinalCut>"
                .to_owned(),
            30.0 * 30.0 / 2.0 * 800.0,
        ),
        // Two planes at 60 degrees through the middle leave a point: on either side a triangle of 50 x 50 cot 60.
        (
            "<DoubleCut ReferencePlaneID=\"3\"><Orientation>end</Orientation><StartX>2000</StartX>\
             <StartY>50</StartY><Angle1>120</Angle1><Angle2>60</Angle2></DoubleCut>"
                .to_owned(),
            50.0 * 50.0 / 3.0_f64.sqrt() * 200.0,
        ),
        // A groove along side 4, open at both ends: 20 wide and 15 deep.
        (
            format!(
                "<Lap ReferencePlaneID=\"4\"><Orientation>start</Orientation><StartY>90</StartY><Width>20</Width><Depth>15</Depth>{}</Lap>",
                limits("FaceLimitedStart=\"no\" FaceLimitedEnd=\"no\" FaceLimitedTop=\"no\"")
            ),
            2000.0 * 20.0 * 15.0,
        ),
        // A mortise 60 long and 40 wide that begins 25 below side 1, 50 deep from there: a tool goes in from outside.
        (
            "<Mortise ReferencePlaneID=\"1\"><StartX>700</StartX><StartY>50</StartY><StartDepth>25</StartDepth>\
             <Length>60</Length><Width>40</Width><Depth>50</Depth></Mortise>"
                .to_owned(),
            60.0 * 40.0 * 75.0,
        ),
        // A tenon 40 wide and 30 long over the whole height.
        (
            "<Tenon ReferencePlaneID=\"3\"><Orientation>end</Orientation><StartX>1970</StartX><StartY>50</StartY>\
             <LengthLimitedTop>no</LengthLimitedTop><LengthLimitedBottom>no</LengthLimitedBottom>\
             <Width>40</Width><Height>30</Height></Tenon>"
                .to_owned(),
            60.0 * 30.0 * 200.0,
        ),
        // A birdsmouth 60 wide between two walls, square, 40 deep: a triangle with two sides at 45 degrees.
        (
            "<BirdsMouth ReferencePlaneID=\"1\"><Orientation>start</Orientation><StartX>900</StartX><StartY>20</StartY>\
             <StartDepth>40</StartDepth><Angle>90</Angle><Inclination1>45</Inclination1><Inclination2>135</Inclination2><Depth>40</Depth>\
             <Width>60</Width><FaceLimitedFront>yes</FaceLimitedFront><FaceLimitedBack>yes</FaceLimitedBack></BirdsMouth>"
                .to_owned(),
            40.0 * 40.0 * 60.0,
        ),
        // A seat at 20 degrees and a second face at 50 meet 70 deep, and the third stands 30 along the seat: 30 sin 20 higher
        // there, and level 30 sin 30 / sin 50 away from the second. So wide is the notch from that height up to the side; below
        // it is a triangle.
        (
            "<BirdsMouth ReferencePlaneID=\"1\"><Orientation>start</Orientation><StartX>900</StartX>\
             <StartDepth>70</StartDepth><Inclination1>20</Inclination1><Inclination2>50</Inclination2>\
             <WidthCounterPartLimited>yes</WidthCounterPartLimited><WidthCounterPart>30</WidthCounterPart></BirdsMouth>"
                .to_owned(),
            {
                let [low, wide] = [
                    30.0 * 20.0_f64.to_radians().sin(),
                    15.0 / 50.0_f64.to_radians().sin(),
                ];
                wide * (70.0 - low / 2.0) * 100.0
            },
        ),
        // A lap over the whole width that leaves 0.005 of the height. On the face behind, its floor would cut the bar in two.
        (
            lap(
                "start",
                [500.0, 0.0],
                [90.0, 90.0],
                [300.0, 100.0, 199.995],
                "no",
            ),
            300.0 * 100.0 * 199.995,
        ),
    ];
    for (processing, gone) in cases {
        let import = read(&bar(&processing));
        let part = &import.parts[0];
        assert_eq!(part.unread, Default::default(), "{processing}");
        let (volume, ..) = made(part);
        assert!(
            close(volume, BAR - gone, 1e-7, 1e-3),
            "{processing}: {} gone, by hand {gone}",
            BAR - volume
        );
    }
}

type Values<'a> = &'a [(&'a str, &'a str)];
/// One processing on side 1 of the bar: what the file says, what it leaves out with the default of the schema, and the
/// volume that goes.
type LeftOut<'a> = (&'a str, Values<'a>, Values<'a>, f64);

/// A value that is not there, one that is empty and one that says the default are the same. The defaults are copied from
/// the tables of the manual and the schema 2.1.0; what goes is worked out from them by hand.
#[test]
fn what_a_file_leaves_out_has_the_default_of_the_schema() {
    // The round ends of a mortise are chords: a quarter with radius 20 has n triangles.
    let n = f64::from(tenon_strokes(20.0));
    let quarter = n * 20.0 * 20.0 * (PI / 2.0 / n).sin() / 2.0;
    let cases: [LeftOut; 19] = [
        // Square at 100.
        (
            "JackRafterCut",
            &[("Orientation", "start"), ("StartX", "100")],
            &[
                ("StartY", "0"),
                ("StartDepth", "0"),
                ("Angle", "90"),
                ("Inclination", "90"),
            ],
            100.0 * 100.0 * 200.0,
        ),
        // At 45 degrees through the corner.
        (
            "JackRafterCut",
            &[("Orientation", "start"), ("Angle", "45")],
            &[("StartX", "0")],
            100.0 * 100.0 / 2.0 * 200.0,
        ),
        // The edge goes, 20 x 20 / 2, over the whole length.
        (
            "LongitudinalCut",
            &[],
            &[
                ("StartX", "0"),
                ("StartY", "20"),
                ("Inclination", "45"),
                ("StartLimited", "no"),
                ("EndLimited", "no"),
                ("DepthLimited", "no"),
            ],
            200.0 * 2000.0,
        ),
        // The same with square ends.
        (
            "LongitudinalCut",
            &[
                ("StartX", "500"),
                ("StartLimited", "yes"),
                ("EndLimited", "yes"),
                ("Length", "800"),
            ],
            &[("AngleStart", "90"), ("AngleEnd", "90")],
            200.0 * 800.0,
        ),
        // All goes but a triangle at the start, from the middle of the side at 45 degrees to the edge.
        (
            "DoubleCut",
            &[("Orientation", "end")],
            &[
                ("StartX", "0"),
                ("StartY", "50"),
                ("Angle1", "45"),
                ("Inclination1", "90"),
                ("Angle2", "90"),
                ("Inclination2", "90"),
            ],
            BAR - 50.0 * 50.0 / 2.0 * 200.0,
        ),
        // Half in the wood, as it stands on the edge.
        (
            "Drilling",
            &[("StartX", "500")],
            &[
                ("StartY", "0"),
                ("Angle", "0"),
                ("Inclination", "90"),
                ("DepthLimited", "yes"),
                ("Depth", "50"),
                ("Diameter", "20"),
            ],
            PI * 100.0 / 2.0 * 50.0,
        ),
        // Deeper, in the middle and half before the start.
        (
            "Drilling",
            &[("StartY", "50"), ("Depth", "80")],
            &[("StartX", "0"), ("DepthLimited", "yes")],
            PI * 100.0 / 2.0 * 80.0,
        ),
        (
            "Lap",
            &[("Orientation", "start")],
            &[
                ("StartX", "0"),
                ("StartY", "0"),
                ("Angle", "90"),
                ("Inclination", "90"),
                ("Slope", "0"),
                ("Length", "100"),
                ("Width", "50"),
                ("Depth", "40"),
                ("LeadAngleParallel", "yes"),
                ("LeadInclinationParallel", "yes"),
                (LIMITS, ALL_BUT_THE_TOP),
            ],
            100.0 * 50.0 * 40.0,
        ),
        (
            "Mortise",
            &[],
            &[
                ("StartX", "0"),
                ("StartY", "50"),
                ("StartDepth", "0"),
                ("Angle", "0"),
                ("Inclination", "90"),
                ("Slope", "90"),
                ("LengthLimitedTop", "yes"),
                ("LengthLimitedBottom", "yes"),
                ("Length", "80"),
                ("Width", "40"),
                ("Depth", "40"),
                ("Shape", "automatic"),
            ],
            80.0 * 40.0 * 40.0,
        ),
        (
            "Mortise",
            &[("StartX", "500"), ("Shape", "radius")],
            &[("ShapeRadius", "20")],
            (40.0 * 40.0 + 4.0 * quarter) * 40.0,
        ),
        (
            "Tenon",
            &[("Orientation", "end"), ("StartX", "1960")],
            &[
                ("StartY", "50"),
                ("StartDepth", "50"),
                ("Angle", "90"),
                ("Inclination", "90"),
                ("Rotation", "90"),
                ("LengthLimitedTop", "yes"),
                ("LengthLimitedBottom", "yes"),
                ("Length", "80"),
                ("Width", "40"),
                ("Height", "40"),
                ("Shape", "automatic"),
                ("Chamfer", "no"),
            ],
            (100.0 * 200.0 - 80.0 * 40.0) * 40.0,
        ),
        (
            "Tenon",
            &[
                ("Orientation", "end"),
                ("StartX", "1960"),
                ("Shape", "radius"),
            ],
            &[("ShapeRadius", "20")],
            (100.0 * 200.0 - 40.0 * 40.0 - 4.0 * quarter) * 40.0,
        ),
        // A square notch with both faces at 45 degrees, of which half lies before the start.
        (
            "BirdsMouth",
            &[("Orientation", "start")],
            &[
                ("StartX", "0"),
                ("StartY", "0"),
                ("StartDepth", "20"),
                ("Angle", "90"),
                ("Inclination1", "45"),
                ("Inclination2", "135"),
                ("Width", "0"),
                ("WidthCounterPartLimited", "no"),
                ("HeightCounterPartLimited", "no"),
                ("FaceLimitedFront", "no"),
                ("FaceLimitedBack", "no"),
                ("LeadAngleParallel", "yes"),
                ("LeadInclinationParallel", "yes"),
                ("RafterNailHole", "no"),
            ],
            20.0 * 20.0 / 2.0 * 100.0,
        ),
        // With a width both ends of its valley have a depth.
        (
            "BirdsMouth",
            &[
                ("Orientation", "start"),
                ("StartX", "500"),
                ("Width", "100"),
            ],
            &[("Depth", "20")],
            20.0 * 20.0 * 100.0,
        ),
        // 100 deep the seat is 100 x sqrt 2 long; behind 120 of it a triangle stays.
        (
            "BirdsMouth",
            &[
                ("Orientation", "start"),
                ("StartX", "500"),
                ("StartDepth", "100"),
                ("WidthCounterPartLimited", "yes"),
            ],
            &[("WidthCounterPart", "120")],
            (100.0 * 100.0 - (100.0 * 2.0_f64.sqrt() - 120.0).powi(2) / 2.0) * 100.0,
        ),
        (
            "Pocket",
            &[("StartDepth", "30")],
            &[
                ("StartX", "0"),
                ("StartY", "0"),
                ("Angle", "0"),
                ("Inclination", "0"),
                ("Slope", "0"),
                ("Length", "200"),
                ("Width", "50"),
                ("InternalAngle", "90"),
                ("TiltRefSide", "90"),
                ("TiltEndSide", "90"),
                ("TiltOppSide", "90"),
                ("TiltStartSide", "90"),
                (LIMITS, ALL_BUT_THE_TOP),
            ],
            200.0 * 50.0 * 30.0,
        ),
        // At the tip 180 goes under the blunt 20, and 200 further on still the 20 of the other end.
        (
            "SimpleScarf",
            &[("Orientation", "start")],
            &[
                ("StartX", "0"),
                ("Length", "200"),
                ("DepthRefSide", "20"),
                ("DepthOppSide", "20"),
                ("NumDrillHole", "0"),
            ],
            (180.0 + 20.0) / 2.0 * 200.0 * 100.0,
        ),
        // Two teeth 20 deep that together are as long as the strut is wide at 45 degrees: 200 x sqrt 2.
        (
            "StepJointNotch",
            &[("Orientation", "start"), ("StrutInclination", "135")],
            &[
                ("StartX", "0"),
                ("NotchLimited", "no"),
                ("StepDepth", "20"),
                ("HeelDepth", "20"),
                ("StrutHeight", "200"),
                ("StepShape", "double"),
                ("Mortise", "no"),
            ],
            200.0 * 2.0_f64.sqrt() * 20.0 / 2.0 * 100.0,
        ),
        (
            "StepJointNotch",
            &[
                ("Orientation", "start"),
                ("StrutInclination", "135"),
                ("NotchLimited", "yes"),
            ],
            &[("StartY", "0"), ("NotchWidth", "20")],
            200.0 * 2.0_f64.sqrt() * 20.0 / 2.0 * 20.0,
        ),
    ];
    for (kind, said, left_out, gone) in cases {
        let written = |values: Values, is_empty: bool| -> String {
            let element = |(name, value): &(&str, &str)| match (*name, is_empty) {
                (LIMITS, true) => format!("<{LIMITS}/>"),
                (LIMITS, false) => format!("<{LIMITS} {value}/>"),
                (_, true) => format!("<{name}/>"),
                (_, false) => format!("<{name}>{value}</{name}>"),
            };
            values.iter().map(element).collect()
        };
        let part = |rest: String| {
            let said = written(said, false);
            let text = bar(&format!(
                "<{kind} ReferencePlaneID=\"1\">{said}{rest}</{kind}>"
            ));
            read(&text).parts.remove(0)
        };
        let whole = part(written(left_out, false));
        assert_eq!(whole.unread, Default::default(), "{kind} {said:?}");
        let (volume, ..) = made(&whole);
        assert!(
            close(volume, BAR - gone, 1e-7, 1e-3),
            "{kind} {said:?}: {} gone, by hand {gone}",
            BAR - volume
        );
        assert_eq!(part(String::new()), whole, "{kind} {said:?}: left out");
        assert_eq!(
            part(written(left_out, true)),
            whole,
            "{kind} {said:?}: empty"
        );
    }
}

const LIMITS: &str = "MachiningLimits";
const ALL_BUT_THE_TOP: &str = "FaceLimitedStart=\"yes\" FaceLimitedEnd=\"yes\" FaceLimitedFront=\"yes\" \
    FaceLimitedBack=\"yes\" FaceLimitedBottom=\"yes\" FaceLimitedTop=\"no\"";

/// In version 2.0 the schema lets a hole go through that says nothing of it, since 2.1 it is limited. Where the version cannot
/// be read, such a hole is not read either; the second one, which says that it is limited, has its 50 by default.
#[test]
fn the_version_of_a_file_says_whether_a_hole_goes_through() {
    let holes = bar(
        "<Drilling ReferencePlaneID=\"1\"><StartX>500</StartX><StartY>50</StartY></Drilling>\
         <Drilling ReferencePlaneID=\"1\"><StartX>900</StartX><StartY>50</StartY><DepthLimited>yes</DepthLimited></Drilling>",
    );
    for (version, deep) in [
        (" Version=\"2.0.0\"", 200.0),
        (" Version=\"2.1.0\"", 50.0),
        (" Version=\"2.4.0\"", 50.0),
        (" Version=\"nonsense\"", 0.0),
        (" Version=\"2.0.nonsense\"", 0.0),
        ("", 0.0),
    ] {
        let import = read(&holes.replace(" Version=\"2.3.1\"", version));
        let unread = import.parts[0].unread.kinds.get("Drilling").copied();
        assert_eq!(unread, (deep == 0.0).then_some(1), "{version}");
        let (volume, ..) = made(&import.parts[0]);
        assert!(
            close(volume, BAR - PI * 100.0 * (deep + 50.0), 1e-7, 1e-3),
            "{version}: {volume}"
        );
    }
}

/// A `Lap` on side 1 of the bar with its start face at 90 degrees or not. The strict reader of the tests wants every parameter.
fn lap(end: &str, at: [f64; 2], angles: [f64; 2], size: [f64; 3], walls: &str) -> String {
    let ([x, y], [angle, inclination], [length, width, depth]) = (at, angles, size);
    format!(
        "<Lap ReferencePlaneID=\"1\"><Orientation>{end}</Orientation><StartX>{x}</StartX><StartY>{y}</StartY>\
         <Angle>{angle}</Angle><Inclination>{inclination}</Inclination><Slope>0</Slope><Length>{length}</Length>\
         <Width>{width}</Width><Depth>{depth}</Depth><LeadAngleParallel>yes</LeadAngleParallel>\
         <LeadInclinationParallel>yes</LeadInclinationParallel><MachiningLimits FaceLimitedStart=\"yes\" \
         FaceLimitedEnd=\"yes\" FaceLimitedFront=\"{walls}\" FaceLimitedBack=\"{walls}\" FaceLimitedBottom=\"yes\" \
         FaceLimitedTop=\"no\"/></Lap>"
    )
}

/// A leaning start face takes the floor of a lap with it: they are square to each other, `Length` lies in the floor, and
/// `Depth` goes from the side straight down to where they meet (manual p. 31 and 32). Below, points are given as x along
/// the bar, depth under side 1 and the way across it, which is 100.
#[test]
fn a_leaning_lap_has_its_floor_square_to_the_start_face() {
    let root = 2.0_f64.sqrt();
    type Case = (String, f64, Vec<[f64; 3]>);
    let cases: [Case; 5] = [
        // At 135 degrees the face goes down away from the wood, to x = 530 at a depth of 30, and the floor up again to x = 560: a
        // triangle of 60 x 30 / 2. The second face stands 20 before that along both ways and takes 20 x 10 / 2 off.
        (
            lap(
                "start",
                [500.0, 0.0],
                [90.0, 135.0],
                [20.0 * root, 100.0, 30.0],
                "no",
            ),
            (900.0 - 100.0) * 100.0,
            vec![
                [500.0, 0.0, 0.0],
                [530.0, 30.0, 0.0],
                [550.0, 10.0, 100.0],
                [540.0, 0.0, 100.0],
            ],
        ),
        // At 45 degrees it goes under the wood, to x = 470, and the floor on down for 100 each way. The second face comes up at
        // x = 700. With the floor drawn back up to x = 440 it is a triangle of 260 x 130 / 2 without one of 60 x 30 / 2.
        (
            lap(
                "start",
                [500.0, 0.0],
                [90.0, 45.0],
                [100.0 * root, 100.0, 30.0],
                "no",
            ),
            (16_900.0 - 900.0) * 100.0,
            vec![
                [500.0, 0.0, 0.0],
                [470.0, 30.0, 0.0],
                [570.0, 130.0, 100.0],
                [700.0, 0.0, 100.0],
            ],
        ),
        // The same the other way round and 20 long: from 100 x 50 / 2 goes 60 x 30 / 2.
        (
            lap(
                "end",
                [1500.0, 0.0],
                [90.0, 45.0],
                [20.0 * root, 100.0, 30.0],
                "no",
            ),
            (2_500.0 - 900.0) * 100.0,
            vec![
                [1500.0, 0.0, 0.0],
                [1530.0, 30.0, 0.0],
                [1510.0, 50.0, 100.0],
                [1460.0, 0.0, 100.0],
            ],
        ),
        // Oblique too, like the laps of a hip rafter. The line goes 100 x cot 60 towards the wood over the width. At 120 degrees the
        // floor lies 30 beside it, 30 x tan 60 deep, and comes up 30 + 90 = 120 beside it, along the bar 1 / sin 60 of that.
        // The triangle is 120 x 51.96 / 2 and 100 / sin 60 long.
        (
            lap(
                "end",
                [1500.0, 0.0],
                [60.0, 120.0],
                [200.0, 100.0, 30.0 * 3.0_f64.sqrt()],
                "no",
            ),
            360_000.0,
            vec![
                [1500.0, 0.0, 0.0],
                [1_465.358_984, 51.961_524, 0.0],
                [1_361.435_935, 0.0, 0.0],
                [1_557.735_027, 0.0, 100.0],
                [1_523.094_011, 51.961_524, 100.0],
                [1_419.170_962, 0.0, 100.0],
            ],
        ),
        // The triangle of the first one between two walls.
        (
            lap(
                "start",
                [500.0, 20.0],
                [90.0, 135.0],
                [100.0, 50.0, 30.0],
                "yes",
            ),
            900.0 * 50.0,
            vec![[530.0, 30.0, 20.0], [530.0, 30.0, 70.0], [560.0, 0.0, 20.0]],
        ),
    ];
    let ours =
        "<UserAttributes><UserAttribute Name=\"FratoCAD.Elements\" Value=\"E1\"/></UserAttributes>";
    for (processing, gone, corners) in cases {
        let text = bar(&processing).replace(PLACE, &format!("{PLACE}{ours}"));
        let import = read(&text);
        assert_eq!(import.parts[0].unread, Default::default(), "{processing}");
        assert_eq!(import.warning(), None);
        let root = parse(&text);
        let again = solids(root.kid("Project").kid("Parts").kid("Part"));
        for (which, solid) in [("import", &solid(&import.parts[0])), ("tests", &again[0].1)] {
            let volume = solid.volume().unwrap();
            assert!(
                close(volume, BAR - gone, 1e-8, 1e-3),
                "{which}: {processing}: {} gone, by hand {gone}",
                BAR - volume
            );
            // `PLACE` turns X, Y and Z of the part to those of the world after next.
            for [x, depth, across] in &corners {
                let at = DVec3::new(1000.0 + across, *x, 500.0 + depth);
                let there = solid
                    .corners()
                    .unwrap()
                    .iter()
                    .any(|c| c.distance(at) < 1e-4);
                assert!(there, "{which}: {processing}: no corner at {at}");
            }
        }
    }
}

/// A hip over two plates at right angles. Both pockets share a floor and two walls,
/// but the file measures one from the far end of the plate, using different axes.
#[test]
fn the_two_pockets_of_a_hip_make_one_seat() {
    let first = r#"<Pocket ReferencePlaneID="1">
        <StartX>2099.783108</StartX><StartY>-1554.004364</StartY><StartDepth>-692.885842</StartDepth>
        <Angle>48.540941</Angle><Inclination>-19.34737</Inclination><Slope>-20.556045</Slope>
        <Length>120</Length><Width>2282.546862</Width><MachiningLimits FaceLimitedFront="no"/>
    </Pocket>"#;
    let second = r#"<Pocket ReferencePlaneID="1">
        <StartX>673.887387</StartX><StartY>60</StartY><StartDepth>63.309558</StartDepth>
        <Angle>-48.540941</Angle><Inclination>-19.34737</Inclination><Slope>20.556045</Slope>
        <Length>120</Length><Width>2282.546862</Width><MachiningLimits FaceLimitedBack="no"/>
    </Pocket>"#;
    // An unrelated 20 x 20 x 10 pocket between the two must make no difference.
    let other = r#"<Pocket ReferencePlaneID="1">
        <StartX>1200</StartX><StartY>20</StartY><StartDepth>10</StartDepth>
        <Length>20</Length><Width>20</Width>
    </Pocket>"#;

    // Roof pitch 3:4, hence 3 : 4√2 along the hip. At distance u from the centre
    // the outer edge of the plates is u further in along the horizontal diagonal.
    // The triangular seat starts at x = (400√2 + u)/cos and is d = 63.309558 - u sin
    // deep, so its base is d/(sin cos). Integrate d²/(2 sin cos) on both halves.
    let sin = 3.0 / 41_f64.sqrt();
    let cos = 4.0 * 2_f64.sqrt() / 41_f64.sqrt();
    let depth = 63.309558;
    let edge = depth - 60.0 * sin;
    let gone = 20.0 * (depth * depth + depth * edge + edge * edge) / (sin * cos);
    let length = 4210.247008;
    for (a, b) in [(first, second), (second, first)] {
        let import = read(&file(&format!(
            r#"<Part Length="{length}" Width="120" Height="240" Count="1">{PLACE}
            <Processings>{a}{other}{b}</Processings></Part>"#
        )));
        let part = &import.parts[0];
        assert_eq!(part.unread, Default::default());
        let body = solid(part);
        let volume = body.volume().unwrap();
        assert!(
            (volume - (length * 120.0 * 240.0 - gone - 4000.0)).abs() < 1.0,
            "{volume}"
        );
        let corners = body.corners().unwrap();
        for across in [0.0_f64, 60.0, 120.0] {
            let u = (across - 60.0).abs();
            let start = (400.0 * 2_f64.sqrt() + u) / cos;
            let d = depth - u * sin;
            // The heel stands square to the level seat. PLACE maps width to world X.
            let corner = |x, z| {
                let at = DVec3::new(1000.0 + across, x, 500.0 + z);
                assert!(corners.iter().any(|c| c.distance(at) < 1e-4), "{at}");
            };
            corner(start, 0.0);
            corner(start + d * sin / cos, d);
            if u > 0.0 {
                corner(start + d / (sin * cos), 0.0);
            }
        }
    }
}

/// Equal 45° pitches give sin = 1/√3 and cos = √(2/3) along the hip.
/// As in the preceding integral with depth 45 and edge depth 45 - 60/√3,
/// the seat takes 110243.44 mm³. Its second pocket starts at the far corner.
#[test]
fn a_hip_seat_measured_from_the_far_corner_keeps_its_solid() {
    let xml = r#"<BTLx Version="2.1.0"><Project><Parts><Part Length="6000" Height="240" Width="120" Count="1">
        <Transformations><Transformation><Position>
        <ReferencePoint X="0" Y="0" Z="0"/><XVector X="1" Y="0" Z="0"/><YVector X="0" Y="1" Z="0"/></Position></Transformation></Transformations>
        <Processings>
        <Pocket ReferencePlaneID="1"><StartX>2640.875002</StartX><StartY>-2072.127730</StartY><StartDepth>-1185.984519</StartDepth>
        <Angle>50.768480</Angle><Inclination>-24.094843</Inclination><Slope>-26.565051</Slope>
        <Length>120</Length><Width>3015.283953</Width>
        <MachiningLimits FaceLimitedFront="no"/></Pocket>
        <Pocket ReferencePlaneID="1"><StartX>2710.157034</StartX><StartY>2107.274916</StartY><StartDepth>-1234.974314</StartDepth>
        <Angle>129.231520</Angle><Inclination>24.094843</Inclination><Slope>-26.565051</Slope>
        <Length>120</Length><Width>3015.283953</Width>
        <MachiningLimits FaceLimitedFront="no"/></Pocket>
        </Processings></Part></Parts></Project></BTLx>"#;
    let import = read(xml);
    let part = &import.parts[0];
    assert_eq!(part.unread, Default::default());
    let body = solid(part);
    let volume = body.volume().unwrap();
    assert!((volume - 172_689_756.56).abs() < 1.0, "{volume}");
    let corners = body.corners().unwrap();
    assert_eq!(corners.len(), 16);
    // At the centre the heel meets the underside 45 tan(pitch) before the seat.
    for (x, y) in [(900.0, 45.0), (900.0 - 45.0 / 2_f64.sqrt(), 0.0)] {
        let at = DVec3::new(x, y, 60.0);
        assert!(corners.iter().any(|c| c.distance(at) < 1e-4), "{at}");
    }
}

/// The two lower pockets alone can share their floor. With the cut from above
/// that would leave nothing, so the part must use the original planes instead.
#[test]
fn a_later_cut_can_rule_out_sharing_a_pocket_floor() {
    let import = read(&bar(r#"<Pocket ReferencePlaneID="1">
        <StartX>-10</StartX><StartY>-10</StartY><StartDepth>100</StartDepth>
        <Length>1110</Length><Width>120</Width></Pocket>
        <Pocket ReferencePlaneID="1">
        <StartX>1000</StartX><StartY>-10</StartY><StartDepth>99.9991</StartDepth>
        <Length>1010</Length><Width>120</Width></Pocket>
        <Pocket ReferencePlaneID="3">
        <StartX>-10</StartX><StartY>-10</StartY><StartDepth>100</StartDepth>
        <Length>2020</Length><Width>120</Width></Pocket>"#));
    let (volume, low, high) = made(&import.parts[0]);
    // From x = 1100 to 2000, a skin 100 wide and 0.0009 thick remains.
    assert!((volume - 81.0).abs() < 0.001, "{volume}");
    assert!(low.distance(DVec3::new(1000.0, 1100.0, 599.9991)) < 1e-5);
    assert!(high.distance(DVec3::new(1100.0, 2000.0, 600.0)) < 1e-5);
}

/// The floors agree at the start of the blank, not at the step 1500 mm along it.
#[test]
fn nearly_parallel_pocket_floors_keep_a_real_step() {
    let import = read(&bar(r#"<Pocket ReferencePlaneID="1">
        <StartX>1000</StartX><StartY>10</StartY><StartDepth>20</StartDepth>
        <Length>500</Length><Width>40</Width>
    </Pocket>
    <Pocket ReferencePlaneID="1">
        <StartY>40</StartY><StartDepth>20</StartDepth><Inclination>-0.002</Inclination>
        <Length>2000</Length><Width>20</Width>
        <MachiningLimits FaceLimitedStart="no" FaceLimitedEnd="no"/>
    </Pocket>"#));
    let corners = solid(&import.parts[0]).corners().unwrap();
    // PLACE puts the end corner of the first pocket at (1050, 1500, 520).
    // The second floor has risen by 1500 tan(0.002°) there, about 0.052 mm.
    for z in [520.0, 520.0 - 1500.0 * 0.002_f64.to_radians().tan()] {
        let at = DVec3::new(1050.0, 1500.0, z);
        assert!(corners.iter().any(|c| c.distance(at) < 1e-4), "{at}");
    }
}

/// Up to 0.6.0 we wrote the floor parallel to the side whatever the start face did. The first lap above was then a strip 20 x sqrt 2
/// between two faces at 45 degrees, so 40 along the bar, 30 deep.
#[test]
fn old_files_of_ours_have_level_laps_and_a_warning() {
    let leaning = lap(
        "start",
        [500.0, 0.0],
        [90.0, 135.0],
        [20.0 * 2.0_f64.sqrt(), 100.0, 30.0],
        "no",
    );
    let upright = lap(
        "start",
        [500.0, 0.0],
        [90.0, 90.0],
        [40.0, 100.0, 30.0],
        "no",
    );
    // Nobody saws a tilt as small as that of a timber drawn 0.0007 beside its place over 1000.
    let nearly = upright.replace("<Inclination>90<", "<Inclination>90.00004<");
    assert_ne!(nearly, upright);
    let (level, square) = (40.0 * 30.0 * 100.0, 80_000.0);
    for (program, version, processing, gone, warns) in [
        ("FratoCAD", "0.1.0", &leaning, level, true),
        ("FratoCAD", "0.6.0", &leaning, level, true),
        ("FratoCAD", "0.6.0", &upright, level, false),
        ("FratoCAD", "0.6.0", &nearly, level, false),
        ("FratoCAD", "0.6.1", &leaning, square, false),
        ("FratoCAD", "0.10.0", &leaning, square, false),
        ("FratoCAD", "", &leaning, square, false),
        ("Other", "0.6.0", &leaning, square, false),
    ] {
        let header = format!("ProgramName=\"{program}\" ProgramVersion=\"{version}\"");
        let import = read(&bar(processing).replace("ProgramName=\"Other\"", &header));
        let (volume, ..) = made(&import.parts[0]);
        assert!(close(volume, BAR - gone, 1e-8, 1e-3), "{header}: {volume}");
        assert_eq!(import.warning().is_some(), warns, "{header}");
    }
    let header = "ProgramName=\"FratoCAD\" ProgramVersion=\"0.6.0\"";
    let own = bar(&leaning).replace("ProgramName=\"Other\"", header);
    let edited = own.replace(
        "</FileHistory>",
        "<EditingProgram ProgramName=\"Other\"/></FileHistory>",
    );
    assert_ne!(edited, own);
    for (text, is_edited) in [(own, false), (edited, true)] {
        let warning = read(&text).warning().unwrap();
        let says = warning.de.contains("Ein anderes Programm hat die Datei");
        assert!(warning.is_warning && says == is_edited, "{warning:?}");
    }
}

/// A plane of the file's own, 500 along the part on side 1 and looking the same way as it: the hole comes out there.
#[test]
fn a_part_stands_where_the_file_says() {
    let text = file(&format!(
        r#"<Part Length="2000" Width="100" Height="200" Designation="Purlin" SingleMemberNumber="7" Storey="EG"
        Group="Roof" Package="A" Material="GL24h" Comment="c"><UserAttributes><UserAttribute Name="Coat" Value="oil"/>
        </UserAttributes>{PLACE}<UserReferencePlanes><UserReferencePlane ID="101"><Position>
        <ReferencePoint X="500" Y="0" Z="0"/><XVector X="1" Y="0" Z="0"/><YVector X="0" Y="0" Z="1"/></Position>
        </UserReferencePlane></UserReferencePlanes><Processings><Drilling ReferencePlaneID="101"><StartX>100</StartX>
        <StartY>50</StartY><DepthLimited>no</DepthLimited><Diameter>20</Diameter></Drilling></Processings></Part>"#
    ));
    // Windows programs write UTF-16 with a mark, others put the name of their namespace before every element.
    let mut wide = vec![0xFF, 0xFE];
    wide.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    let named = text
        .replace("</", "</b:")
        .replace('<', "<b:")
        .replace("<b:/b:", "</b:");
    let named = named.replace("<b:?", "<?").replace("xmlns=", "xmlns:b=");
    for bytes in [text.as_bytes(), &wide, named.as_bytes()] {
        let import = read_btlx(bytes).unwrap();
        assert_eq!((import.program.as_str(), import.loose), ("Other", 0));
        let part = &import.parts[0];
        let names = [&part.name, &part.storey, &part.group, &part.subgroup];
        assert_eq!(names, ["Purlin", "EG", "Roof", "A"]);
        let rest = [&part.material, &part.comment, &part.number];
        assert_eq!(rest, ["GL24h", "c", "7"]);
        assert_eq!(part.user, [("Coat".to_owned(), "oil".to_owned())]);
        assert!(!part.is_ours);
        // Along Y from (1000, 0, 500), upright, and its width goes along X as Z = X x Y does.
        let (volume, low, high) = made(part);
        assert!(
            (low - DVec3::new(1000.0, 0.0, 500.0)).length() < 1e-6,
            "{low}"
        );
        assert!(
            (high - DVec3::new(1100.0, 2000.0, 700.0)).length() < 1e-6,
            "{high}"
        );
        assert!(close(volume, BAR - PI * 100.0 * 200.0, 1e-6, 1e-3));
        // The rafter lies upright in its own frame.
        let section = Section::Rect {
            width: 100.0,
            height: 200.0,
        };
        assert!(matches!(part.kind, Kind::Beam { section: own, .. } if own == section));
        let [frato_timber::JointParams::Drilling(hole)] =
            &part.joints(ElementId(1), &part.frames[0])[..]
        else {
            panic!("one hole");
        };
        let at = DVec3::new(1050.0, 600.0, 500.0);
        assert!(hole.origin.distance(at) < 1e-6 && hole.direction.distance(DVec3::Z) < 1e-9);
    }
}

/// A sheet with a round corner and a round window, given on side 3 and on side 1, and one without an outline.
#[test]
fn sheets_have_their_outline_with_arcs() {
    let point = |x: f64, y: f64| format!("X=\"{x}\" Y=\"{y}\" Z=\"0\"");
    let line = |x, y| format!("<Line><EndPoint {}/></Line>", point(x, y));
    let arc = |over: (f64, f64), to: (f64, f64)| {
        format!(
            "<Arc><EndPoint {}/><PointOnArc {}/></Arc>",
            point(to.0, to.1),
            point(over.0, over.1)
        )
    };
    let half = 200.0 / 2.0_f64.sqrt();
    let outer = format!(
        "<Contour><StartPoint {}/>{}{}{}{}</Contour>",
        point(0.0, 0.0),
        line(1000.0, 0.0),
        line(1000.0, 400.0),
        arc((800.0 + half, 400.0 + half), (800.0, 600.0)),
        line(0.0, 600.0),
    );
    let window = format!(
        "<Contour><StartPoint {}/>{}{}</Contour>",
        point(200.0, 300.0),
        arc((300.0, 200.0), (400.0, 300.0)),
        arc((300.0, 400.0), (200.0, 300.0)),
    );
    let sheet = |side: u8| {
        format!(
            "<Part Length=\"1000\" Width=\"600\" Height=\"18\">{PLACE}<Outlines><Outline ReferencePlaneID=\"{side}\">\
             {outer}<Apertures><Aperture>{window}</Aperture></Apertures></Outline></Outlines></Part>"
        )
    };
    let plain = "<Part Length=\"1000\" Width=\"600\" Height=\"18\"/>";
    let import = read(&file(&format!("{}{}{plain}", sheet(3), sheet(1))));
    let area = 1000.0 * 600.0 - (4.0 - PI) * 200.0 * 200.0 / 4.0 - PI * 100.0 * 100.0;
    let mut corners = Vec::new();
    for part in &import.parts[..2] {
        assert_eq!(part.unread, Default::default());
        let Kind::Panel { outline, thickness } = &part.kind else {
            panic!("a sheet");
        };
        assert_eq!(*thickness, 18.0);
        // The chords of an arc lie within 0.05 mm of it.
        assert!((outline.area() - area).abs() < 0.05 * (PI * 100.0 + PI * 200.0));
        corners.push(
            outline
                .outer()
                .iter()
                .any(|p| p.distance([1000.0, 600.0].into()) < 1.0),
        );
        corners.push(
            outline
                .outer()
                .iter()
                .any(|p| p.distance([1000.0, 0.0].into()) < 1.0),
        );
    }
    // From below the round corner is on the other side.
    assert_eq!(corners, [false, true, true, false]);
    assert!(matches!(&import.parts[2].kind, Kind::Panel { outline, .. } if outline.area() == 6e5));
    assert_eq!(import.loose, 1);
}

/// Free contours that go through a sheet are its outline and its openings; on which side the tool runs says which.
#[test]
fn free_contours_through_a_sheet_shape_it() {
    let ring = |marks: &str, depth: &str, corners: [(u32, u32); 4]| {
        let point = |(x, y): (u32, u32)| format!("X=\"{x}\" Y=\"{y}\" Z=\"0\"");
        let ends = [corners[1], corners[2], corners[3], corners[0]];
        let lines = ends.map(|to| format!("<Line><EndPoint {}/></Line>", point(to)));
        format!(
            "<FreeContour ReferencePlaneID=\"3\" {marks}><Contour {depth}><StartPoint {}/>{}</Contour></FreeContour>",
            point(corners[0]),
            lines.concat()
        )
    };
    // Anticlockwise, seen from outside.
    let around = [(0, 0), (1000, 0), (900, 600), (0, 600)];
    let window = [(100, 100), (300, 100), (300, 200), (100, 200)];
    let mut clockwise = window;
    clockwise.reverse();
    let trapezium = 950.0 * 600.0;
    let (right, left) = ("ToolPosition=\"right\"", "ToolPosition=\"left\"");
    let (deep, open) = ("Depth=\"18\" DepthBounded=\"yes\"", "DepthBounded=\"no\"");
    let shallow = "Depth=\"9\" DepthBounded=\"yes\"";
    let slanting = "Depth=\"18\" Inclination=\"30\"";
    for (sawn, area, unread) in [
        (ring(right, deep, around), trapezium, 0),
        (
            ring(right, open, around) + &ring(left, deep, window),
            trapezium - 2e4,
            0,
        ),
        (ring(right, deep, clockwise), 6e5 - 2e4, 0),
        (ring("CounterSink=\"yes\"", deep, window), 6e5 - 2e4, 0),
        (ring("", deep, window), 6e5, 1),
        (ring(left, shallow, window), 6e5, 1),
        (ring(left, slanting, window), 6e5, 1),
    ] {
        let import = read(&file(&format!(
            "<Part Length=\"1000\" Width=\"600\" Height=\"18\"><Processings>{sawn}</Processings></Part>"
        )));
        let part = &import.parts[0];
        let Kind::Panel { outline, .. } = &part.kind else {
            panic!("a sheet");
        };
        assert!(
            (outline.area() - area).abs() < 1e-6,
            "{sawn}: {}",
            outline.area()
        );
        let count: usize = part.unread.kinds.values().sum();
        assert_eq!((count, part.unread.outlines), (unread, 0), "{sawn}");
    }
}

/// Pieces without a place lie beside each other; what is not understood is counted by its kind, never guessed.
#[test]
fn what_is_not_read_is_counted() {
    let unknown = "<FreeContour ReferencePlaneID=\"1\"/><FreeContour ReferencePlaneID=\"1\"/>\
        <Marking ReferencePlaneID=\"1\"/><Text ReferencePlaneID=\"1\"/>\
        <Lap ReferencePlaneID=\"1\"><Orientation>start</Orientation><Slope>5</Slope><Length>50</Length><Width>50</Width><Depth>20</Depth></Lap>\
        <Lap ReferencePlaneID=\"3\"><Orientation>start</Orientation><StartX>500</StartX><StartY>20</StartY>\
        <Angle>60</Angle><Length>50</Length><Width>50</Width><Depth>20</Depth></Lap>\
        <Drilling ReferencePlaneID=\"9\"><Diameter>10</Diameter></Drilling>\
        <Drilling ReferencePlaneID=\"1\"><DepthLimited>perhaps</DepthLimited></Drilling>\
        <Tenon ReferencePlaneID=\"1\"><StartX>1960</StartX></Tenon>\
        <Tenon ReferencePlaneID=\"1\"><Orientation>end</Orientation><StartX>1960</StartX><Shape>rounded</Shape>\
        <Chamfer>perhaps</Chamfer></Tenon>\
        <StepJointNotch ReferencePlaneID=\"1\"><Orientation>start</Orientation></StepJointNotch>\
        <JackRafterCut ReferencePlaneID=\"1\"><Orientation>end</Orientation><StartX>2000</StartX></JackRafterCut>\
        <JackRafterCut ReferencePlaneID=\"1\"><Orientation>end</Orientation><StartX>-1</StartX></JackRafterCut>\
        <Mortise ReferencePlaneID=\"1\"><StartX>700</StartX><StartY>50</StartY><Length>60</Length><Width>40</Width>\
        <Depth>50</Depth><Shape>round</Shape></Mortise>";
    let import = read(&bar(unknown));
    let unread = &import.parts[0].unread;
    let kinds: Vec<(&str, usize)> = unread.kinds.iter().map(|(k, n)| (k.as_str(), *n)).collect();
    let expected = [
        ("Drilling", 2),
        ("FreeContour", 2),
        ("JackRafterCut", 1),
        ("Lap", 2),
        // No default: which end it is, and how the strut stands.
        ("StepJointNotch", 1),
        ("Tenon", 2),
    ];
    assert_eq!(kinds, expected);
    assert_eq!((unread.marks, unread.idle, unread.partly), (2, 1, 1));

    let import = read(&file(
        "<Part Length=\"1000\" Width=\"60\" Height=\"120\" Count=\"3\"/><Part Length=\"0\" Width=\"60\" Height=\"60\"/>\
         <Part Length=\"900\" Width=\"80\" Height=\"80\"/>",
    ));
    assert_eq!((import.loose, import.impossible), (4, 1));
    let rows: Vec<f64> = import
        .parts
        .iter()
        .flat_map(|p| &p.frames)
        .map(|f| f.origin().y)
        .collect();
    assert_eq!(rows, [-160.0, -320.0, -480.0, -660.0]);
}

type Is = fn(&ReadError) -> bool;

#[test]
fn bad_files_are_refused() {
    let deep = file(&format!("<Part>{}", "<a>".repeat(100_000)));
    let whole = bar("<Text ReferencePlaneID=\"1\"/>");
    // A few kilobytes that ask for four million holes.
    let bored =
        "<Drilling ReferencePlaneID=\"1\"><StartX>5</StartX><Diameter>1</Diameter></Drilling>"
            .repeat(200);
    let many = file(&format!(
        "<Part Length=\"9\" Width=\"9\" Height=\"9\" Count=\"20000\"><Processings>{bored}</Processings></Part>"
    ));
    let cases: [(&str, Is); 8] = [
        ("", |e| matches!(e, ReadError::Other)),
        ("[GENERAL]\nVERSION: BTL V10\n", |e| {
            matches!(e, ReadError::Other)
        }),
        ("<html><body/></html>", |e| matches!(e, ReadError::Other)),
        (&whole[..whole.len() - 30], |e| {
            matches!(e, ReadError::Broken(_))
        }),
        (&whole.replace("</Processings>", "</Oops>"), |e| {
            matches!(e, ReadError::Broken(_))
        }),
        (&deep, |e| matches!(e, ReadError::TooLarge)),
        (&many, |e| matches!(e, ReadError::TooLarge)),
        (
            &file("<Part Length=\"9\" Width=\"9\" Height=\"9\" Count=\"4000000000\"/>"),
            |e| matches!(e, ReadError::TooLarge),
        ),
    ];
    for (text, is_right) in cases {
        let error = read_btlx(text.as_bytes());
        let head: String = text.chars().take(60).collect();
        assert!(error.as_ref().is_err_and(is_right), "{head}: {error:?}");
    }
}
