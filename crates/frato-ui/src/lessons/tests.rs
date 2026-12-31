//! Goals that the first lesson does not need yet, and those of its kind that go wrong unseen. What the lessons do in
//! the window is tested in `tests/lessons.rs`.

#![allow(clippy::unwrap_used, clippy::panic)]

#[path = "../../tests/host/mod.rs"]
mod host;

use frato_command::{Language, Text};
use serde_json::json;

use super::built::Site;
use super::goal::{Against, Found, Goal, Lies, Model, Part, Side, timbers};
use crate::snapshot::Snapshot;
use host::Host;

const SAYS: Text = Text::new("{is}/{want}", "{is}/{want}");

const fn brace(against: &'static [Against]) -> Goal {
    Goal::Part(Part {
        finds: &["new"],
        lies: Lies::Any,
        section: [80.0, 120.0],
        may_turn: true,
        length: 1000.0,
        against,
        at: &[],
        apart: None,
        only: false,
        thing: SAYS,
        needs: SAYS,
    })
}

const fn at(side: Side) -> Against {
    Against {
        side,
        of: "sill",
        height: SAYS,
        beside: Text::new("beside {is}", "daneben {is}"),
    }
}

/// No lesson around the goal.
fn site(found: &Found) -> Site<'_> {
    Site {
        views: &[],
        steps: &[],
        index: 0,
        found,
        before: found,
        due: 0,
        timbers: &[],
    }
}

/// The timber #1 reaches from 0 to 3000 along x, from 0 to 120 across and from 0 to 200 in height.
#[test]
fn a_goal_sees_what_was_done_and_says_what_still_differs() {
    const UNDER: Goal = brace(&[at(Side::Under)]);
    const AT_END: Goal = brace(&[at(Side::AtEnd)]);
    let beam = |start: [f64; 3], end: [f64; 3], section: [f64; 2]| {
        let [width, height] = section;
        json!({"start": start, "end": end, "width": width, "height": height})
    };
    let along = |x: f64, y: f64, z: f64, section| beam([x, y, z], [x + 1000.0, y, z], section);
    let (upright, flat) = ([80.0, 120.0], [120.0, 80.0]);
    let cases = [
        // Its upper face at 0: 120 or, turned, 80 lower.
        (
            &UNDER,
            "beam.create",
            along(0.0, 0.0, -120.0, upright),
            None,
        ),
        (&UNDER, "beam.create", along(0.0, 0.0, -80.0, flat), None),
        (
            &UNDER,
            "beam.create",
            along(0.0, 0.0, -100.0, upright),
            Some("20/0"),
        ),
        // From 50 to 130 across, where the other one ends at 120.
        (
            &UNDER,
            "beam.create",
            along(0.0, 50.0, -120.0, upright),
            Some("daneben 10"),
        ),
        (
            &AT_END,
            "beam.create",
            along(3000.0, 0.0, 0.0, upright),
            None,
        ),
        (
            &AT_END,
            "beam.create",
            along(-1000.0, 0.0, 80.0, upright),
            None,
        ),
        (
            &AT_END,
            "beam.create",
            along(3015.0, 0.0, 0.0, upright),
            Some("15/0"),
        ),
        (
            &AT_END,
            "beam.create",
            along(3000.0, 0.0, 90.0, upright),
            Some("daneben 10"),
        ),
    ];
    for (goal, command, params, says) in cases {
        let mut host = Host::default();
        host.run(
            "beam.create",
            &beam([0.0; 3], [3000.0, 0.0, 0.0], [120.0, 200.0]),
        );
        let look = |host: &Host| {
            let mut snapshot = Snapshot::default();
            snapshot.refresh(host, &[]);
            let found = Found::from([("sill", 1)]);
            let model = Model {
                snapshot: &snapshot,
                site: site(&found),
                timbers: &timbers(&snapshot, host),
                found: &found,
                tried: &[2].into(),
                is_due: true,
            };
            goal.holds(&model)
        };
        assert_eq!(
            look(&host),
            Err(None),
            "nobody has begun: {command} {params}"
        );
        host.run(command, &params);
        let said = look(&host)
            .map(|_| ())
            .map_err(|miss| miss.unwrap().say(Language::German));
        assert_eq!(said.err().as_deref(), says, "{command} {params}");
    }
}

/// All timbers of the truss have a number; a new one has none.
#[test]
fn every_timber_needs_its_number() {
    let mut host = Host::truss();
    let look = |host: &Host| {
        let mut snapshot = Snapshot::default();
        snapshot.refresh(host, &[]);
        let (found, tried) = (&Found::new(), &[].into());
        let model = Model {
            snapshot: &snapshot,
            site: site(found),
            timbers: &timbers(&snapshot, host),
            found,
            tried,
            is_due: true,
        };
        Goal::Numbered.holds(&model)
    };
    assert_eq!(look(&host), Ok(Found::new()));
    let new = json!({"start": [0, 9000, 0], "end": [500, 9000, 0], "width": 60, "height": 60});
    host.run("beam.create", &new);
    let said = look(&host).unwrap_err().unwrap().say(Language::English);
    assert_eq!(said, "8 timbers have a production number, there are 9.");
}
