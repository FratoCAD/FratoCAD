//! Joints of timbers that are split.

use super::*;

/// What is done to a post, its pieces and the timber that is let into it.
#[derive(Debug, Clone, Copy)]
enum Step {
    /// All pieces of the post at this height.
    Split(i32),
    /// These pieces of it, counted in the order in which they were made.
    Weld(usize, usize),
    /// The guest goes up.
    Up(i32),
    /// All pieces get this width about their axis.
    Wide(i32),
    /// A piece goes 500 away from the guest.
    Away(usize),
    /// A piece is deleted.
    Without(usize),
    Delete,
    Off,
    /// Saved, closed and opened again.
    Again,
}

/// Goes through the steps; gives the post and its pieces.
fn after(steps: &[Step], session: &mut Session, (post, guest, joint): (u64, u64, u64)) -> Vec<u64> {
    let mut pieces = vec![post];
    for step in steps {
        match *step {
            Step::Split(height) => {
                let plane =
                    json!({"elements": pieces, "point": [0, 0, height], "normal": [0, 0, 1]});
                let made = run(session, "modify.split", plane);
                let made: Vec<Vec<u64>> =
                    serde_json::from_value(made.value["pieces"].clone()).unwrap();
                pieces.extend(made.iter().map(|pair| pair[1]));
            }
            Step::Weld(a, b) => {
                let pair = json!({"elements": [pieces[a], pieces[b]]});
                let left = made(&run(session, "modify.merge", pair), "element");
                let gone = [pieces[a], pieces[b]];
                pieces.retain(|id| *id == left || !gone.contains(id));
            }
            Step::Up(by) => {
                let way = json!({"elements": [guest], "by": [0, 0, by]});
                let said = run(session, "modify.move", way);
                // The joint fits as before, so nothing is to be said.
                assert_eq!(said.notes, [], "{steps:?}");
            }
            Step::Wide(width) => {
                let wide = json!({"elements": pieces, "width": width});
                run(session, "modify.section", wide);
            }
            Step::Away(at) => {
                let way = json!({"elements": [pieces[at]], "by": [-500, 0, 0]});
                run(session, "modify.move", way);
            }
            Step::Without(at) => {
                let gone = pieces.remove(at);
                run(session, "edit.delete", json!({"elements": [gone]}));
            }
            Step::Delete => {
                run(session, "edit.delete", json!({"elements": [guest]}));
            }
            Step::Off => {
                let off = json!({"joint": joint, "enabled": false});
                run(session, "joint.edit", off);
            }
            Step::Again => {
                let dir = tempfile::tempdir().unwrap();
                let path = dir.path().join("a.frato");
                run(session, "file.save", json!({"path": path}));
                run(session, "file.open", json!({"path": path}));
            }
        }
    }
    pieces
}

/// A post 160 x 160 x 3000 that is split where a rail 160 x 140 is tenoned into it, from 1400 to 1540 in height. The
/// joint has both pieces, so the post always lacks the same as one that was never split: a mortise of 40 x 60 x 140,
/// wherever the rail is.
#[test]
fn a_mortise_in_a_split_post_goes_with_its_rail() {
    use Step::{Again, Away, Delete, Off, Split, Up, Weld, Wide, Without};
    let post = 160.0 * 160.0 * 3000.0;
    let mortise = 40.0 * 60.0 * 140.0;
    let whole = post - mortise;
    // What is done, what is left of the post, and how many joints there are.
    let cases: [(&[Step], f64, usize); 21] = [
        (&[Split(1470)], whole, 1),
        (&[Split(1470), Again, Weld(0, 1)], whole, 1),
        (&[Split(1470), Up(30)], whole, 1),
        (&[Split(1470), Up(-300)], whole, 1),
        (&[Split(1470), Up(300)], whole, 1),
        // There and back.
        (&[Split(1470), Up(300), Up(-300), Weld(0, 1)], whole, 1),
        (&[Split(1470), Up(-300), Up(300)], whole, 1),
        (&[Split(1470), Up(-300), Up(600)], whole, 1),
        // The mortise ends 20 below the cut, and then goes 40 beyond it.
        (&[Split(1560), Up(60)], whole, 1),
        // The axis of the rail at 1470 is in one piece only, the first or the second.
        (&[Split(1450), Weld(0, 1), Up(300)], whole, 1),
        (&[Split(1500), Up(300), Weld(0, 1)], whole, 1),
        // Three pieces, welded from below and from above.
        (&[Split(1450), Split(1490), Up(-300)], whole, 1),
        (
            &[Split(1450), Split(1490), Weld(0, 1), Weld(0, 1), Up(300)],
            whole,
            1,
        ),
        (
            &[Split(1450), Split(1490), Weld(1, 2), Weld(0, 1), Up(300)],
            whole,
            1,
        ),
        // 200 wide about the axis, and the tenon is as long as before.
        (
            &[Split(1470), Wide(200), Weld(0, 1)],
            post * 200.0 / 160.0 - mortise,
            1,
        ),
        // The upper half of the mortise is in the piece that went, from 1470 to 1540.
        (&[Split(1470), Away(1)], whole + 40.0 * 60.0 * 70.0, 1),
        // The piece that went is not the one that the rail is at.
        (&[Split(1470), Up(300), Away(0)], whole, 1),
        (&[Split(1470), Up(-300), Away(1)], whole, 1),
        // The joint goes on at the upper piece, 1530 long.
        (
            &[Split(1470), Without(0)],
            160.0 * 160.0 * 1530.0 - 40.0 * 60.0 * 70.0,
            1,
        ),
        (&[Split(1470), Delete], post, 0),
        (&[Split(1470), Off], post, 1),
    ];
    for (steps, left, joints) in cases {
        let mut session = real();
        let post = beam(&mut session, [0.0; 3], [0.0, 0.0, 3000.0], 160.0, 160.0);
        let rail = [[160.0, 0.0, 1400.0], [2160.0, 0.0, 1400.0]];
        let rail = beam(&mut session, rail[0], rail[1], 160.0, 140.0);
        let tenon = json!({"guest": rail, "host": post, "thickness": 40, "length": 60, "width": 140,
            "play": 0});
        let tenon = made(&run(&mut session, "joint.tenon", tenon), "joint");
        let pieces = after(steps, &mut session, (post, rail, tenon));
        let is: f64 = pieces.iter().map(|id| volume(&mut session, *id)).sum();
        assert!((left - is).abs() < 1.0, "{steps:?}: {is}, not {left}");
        assert_eq!(session.joints().len(), joints, "{steps:?}");
    }
}

/// A strut 100 x 160 is cut to the side of a sill at y = 160. It is drawn by its corner from x = 1500, 800 along the sill
/// on 1640 across, so its axis, 50 beside that, is 50 x 800 / 1640 = 24.39 longer, and it covers about 111 of the sill to
/// one side of its corner. Wherever the sill is split, the strut keeps its cut: 100 x 160 x (1824.72 + 24.39).
#[test]
fn a_timber_cut_to_another_one_keeps_its_cut_when_that_is_split() {
    for x in [1200, 1380, 1420, 1470, 1499, 1501, 1530, 1700] {
        let mut session = real();
        let sill = beam(&mut session, [0.0; 3], [3000.0, 0.0, 0.0], 160.0, 200.0);
        let line = [[1500.0, 160.0, 20.0], [2300.0, 1800.0, 20.0]];
        let strut = beam(&mut session, line[0], line[1], 100.0, 160.0);
        let trim = json!({"guest": strut, "host": sill});
        run(&mut session, "joint.trim", trim);
        let plane = json!({"elements": [sill], "point": [x, 0, 0], "normal": [1, 0, 0]});
        run(&mut session, "modify.split", plane);
        let is = volume(&mut session, strut);
        assert!((is - 29_585_750.0).abs() < 100.0, "split at {x}: {is}");
        assert_eq!(session.joints()[0].issue, None, "split at {x}");
    }
}

/// A strut stands at 45 degrees with a step on a sill that is split at 2030, in the notch. Without the piece that its axis
/// comes to, the joint no longer fits, and the strut is sawn as it is drawn: 1414.
#[test]
fn a_joint_that_loses_a_piece_and_no_longer_fits_is_named() {
    let mut session = real();
    let sill = beam(&mut session, [0.0; 3], [4000.0, 0.0, 0.0], 160.0, 160.0);
    let line = [[1000.0, 0.0, 1160.0], [2000.0, 0.0, 160.0]];
    let strut = beam(&mut session, line[0], line[1], 160.0, 120.0);
    let step = json!({"guest": strut, "host": sill});
    run(&mut session, "joint.step", step);
    let plane = json!({"elements": [sill], "point": [2030, 0, 0], "normal": [1, 0, 0]});
    let pieces = run(&mut session, "modify.split", plane).value["pieces"][0].clone();
    let gone = json!({"elements": [pieces[1]]});
    let notes = run(&mut session, "edit.delete", gone).notes;
    let said = |text: &str| notes.iter().any(|note| note.de.contains(text));
    assert!(said("passt nicht mehr") && said("#2: 1414"), "{notes:?}");
}

/// Whatever the kind of a joint, and whichever of its timbers is split in the middle of it: no wood comes back, the
/// other timber goes on fitting, and welding gives one joint again.
#[test]
fn a_joint_of_a_split_timber_takes_what_it_took() {
    type Line = [[f64; 3]; 2];
    let post: Line = [[0.0; 3], [0.0, 0.0, 3000.0]];
    // One that leans at 45 degrees on the side of the post at x = 160, from 1400 to 1598 there.
    let brace: Line = [[160.0, 0.0, 1400.0], [1160.0, 0.0, 2400.0]];
    let rail: Line = [[160.0, 0.0, 1400.0], [2160.0, 0.0, 1400.0]];
    let above: Line = [[0.0, 0.0, 3000.0], [0.0, 0.0, 5000.0]];
    // One that crosses the post, half of its width in it, and one that rises at 45 degrees over the head of the post, 50 below
    // its edge at x = 0: the notch reaches from there to x = 50.
    let crossing: Line = [[-500.0, 80.0, 1400.0], [1500.0, 80.0, 1400.0]];
    let rafter: Line = [[-1000.0, 0.0, 1950.0], [1500.0, 0.0, 4450.0]];
    // One at the head of the post, both 160 across: the tenon goes through all of it.
    let corner: Line = [[0.0, 0.0, 2860.0], [2000.0, 0.0, 2860.0]];
    let beside = |x: f64| (json!([x, 0, 0]), json!([1, 0, 0]));
    // The other timber, the joint, which of the two is split (the post is the first), and where.
    let up = |z: f64| (json!([0, 0, z]), json!([0, 0, 1]));
    // Square to the one that leans, through the middle of its end.
    let across = (json!([210, 0, 1450]), json!([1, 0, 1]));
    let step = json!({"kind": "toe", "depth": 30});
    let cases = [
        (brace, "joint.step", step.clone(), 0, up(1430.0)),
        (brace, "joint.step", step, 1, across.clone()),
        (rail, "joint.dovetail", json!({"width": 60}), 0, up(1450.0)),
        (rail, "joint.dovetail", json!({"width": 60}), 0, up(1490.0)),
        (brace, "joint.tenon", json!({}), 0, up(1480.0)),
        (brace, "joint.tenon", json!({}), 1, across.clone()),
        (brace, "joint.trim", json!({}), 1, across),
        (above, "joint.splice", json!({"length": 400}), 0, up(2900.0)),
        (above, "joint.splice", json!({"length": 400}), 1, up(3100.0)),
        // The post cannot be split within the slot: the head would fall into two cheeks.
        (corner, "joint.bridle", json!({}), 1, beside(60.0)),
        (crossing, "joint.half_lap", json!({}), 0, up(1450.0)),
        (crossing, "joint.half_lap", json!({}), 1, beside(60.0)),
        // Only the post loses wood. It is cut as far as the other one goes, so it needs both pieces of that.
        (
            crossing,
            "joint.half_lap",
            json!({"ratio": 1}),
            1,
            beside(60.0),
        ),
        (
            rafter,
            "joint.birdsmouth",
            json!({}),
            1,
            (json!([35, 0, 2985]), json!([1, 0, 1])),
        ),
    ];
    for (line, command, mut params, split, (point, normal)) in cases {
        let mut session = real();
        let first = beam(&mut session, post[0], post[1], 160.0, 160.0);
        let height = if line == above { 160.0 } else { 140.0 };
        let other = beam(&mut session, line[0], line[1], 160.0, height);
        let names = match command {
            "joint.splice" | "joint.half_lap" => ["second", "first"],
            "joint.bridle" => ["first", "second"],
            "joint.birdsmouth" => ["rafter", "purlin"],
            _ => ["guest", "host"],
        };
        params[names[0]] = json!(other);
        params[names[1]] = json!(first);
        run(&mut session, command, params);
        let both = [first, other];
        let was = both.map(|id| volume(&mut session, id));
        let dir = tempfile::tempdir().unwrap();
        let file = json!({"path": dir.path().join("a.btlx")});
        let missing = run(&mut session, "file.export_btlx", file.clone()).notes;
        let plane = json!({"elements": [both[split]], "point": point, "normal": normal});
        let made = run(&mut session, "modify.split", plane);
        let name = format!("{command}, {split} at {point}");
        let pieces: Vec<u64> = serde_json::from_value(made.value["pieces"][0].clone()).unwrap();
        let parts: Vec<f64> = pieces.iter().map(|id| volume(&mut session, *id)).collect();
        let whole = volume(&mut session, both[1 - split]);
        assert!(
            (parts.iter().sum::<f64>() - was[split]).abs() < 1.0,
            "{name}: {parts:?}, {was:?}"
        );
        assert!(
            (whole - was[1 - split]).abs() < 1.0,
            "{name}: {whole}, {was:?}"
        );
        let joints = session.joints();
        assert_eq!(joints.len(), 1, "{name}");
        assert!(joints[0].issue.is_none(), "{name}: {:?}", joints[0].issue);
        assert_eq!(joints[0].elements.len(), 3, "{name}");
        let written = run(&mut session, "file.export_btlx", file).notes;
        assert_eq!(written.len(), missing.len(), "{name}: {written:?}");
        run(&mut session, "modify.merge", json!({"elements": pieces}));
        assert_volume(&mut session, both[split], was[split]);
        assert_eq!(session.joints()[0].elements.len(), 2, "{name}");
    }
}
