//! The landing between two flights: posts, the beams between them, the board on top, and where the
//! second flight begins.
//!
//! Seen in plan: `x` from the front edge of the first step the way up, `y` from the middle of the first
//! flight to the side the stair turns to.

use frato_geom::DVec2;

use crate::build::Outline;
use crate::plan::{Hand, Rules, Stair, Strings, Turn};
use crate::rail::OVER;
use crate::steps::Steps;

pub(crate) struct Landing {
    rules: Rules,
    pub hand: Hand,
    half: bool,
    /// The front edge of the landing over the last riser of the first flight.
    edge: f64,
    /// Where strings meet posts, and the board gets as wide as the posts stand.
    face: f64,
    /// From the first front edge of the second flight to where its strings begin, on the way up.
    front: f64,
    /// From the middle of a flight to that of its posts.
    axis: f64,
    /// From the middle of the first flight to that of the second one of a half turn.
    apart: f64,
    /// The height of its upper side over the lower floor.
    pub level: f64,
    /// How high the strings reach at the posts: those of the first and of the second flight.
    reach: [f64; 2],
}

/// A post: its place in the key, its middle and the height of its top over the lower floor.
pub(crate) struct Post {
    pub name: &'static str,
    pub at: DVec2,
    pub top: f64,
}

/// A beam between two of the posts.
pub(crate) struct Beam {
    pub name: &'static str,
    pub posts: [usize; 2],
}

impl Landing {
    pub fn of(stair: &Stair, turn: Turn, steps: &Steps, first: u32) -> Self {
        let rules = stair.rules;
        let outline = Outline::of_flight(&rules, steps, first, false);
        let level = f64::from(first) * steps.rise;
        // Closed strings end in the middle of the posts and hold them above the landing. Cut ones stay under
        // the treads, and so do their posts.
        let (beside, reach) = match rules.strings {
            Strings::Closed => (
                2.0 * rules.string_thickness,
                [
                    outline.upper_edge(outline.end),
                    level + outline.upper_edge(outline.front),
                ],
            ),
            Strings::Cut => (0.0, [0.0; 2]),
        };
        Self {
            rules,
            hand: turn.hand,
            half: turn.half,
            edge: f64::from(first - 1) * steps.going,
            face: outline.end,
            front: outline.front,
            axis: rules.post_axis(),
            apart: rules.width + beside + stair.gap(turn.gap),
            level,
            reach,
        }
    }

    /// Whether the stair goes back beside the first flight.
    pub fn is_half(&self) -> bool {
        self.half
    }

    /// Where the second flight begins, in its middle, and its way.
    pub fn second(&self) -> (DVec2, DVec2) {
        if self.half {
            let start = DVec2::new(self.face + self.front, self.apart);
            (start, DVec2::NEG_X)
        } else {
            let start = DVec2::new(self.line() + self.axis, self.side() - self.front);
            (start, DVec2::Y)
        }
    }

    /// The middle of the posts at the front.
    fn line(&self) -> f64 {
        self.face + self.rules.post / 2.0
    }

    /// The outer face of the posts of a flight, from its middle.
    fn side(&self) -> f64 {
        self.axis + self.rules.post / 2.0
    }

    pub fn posts(&self) -> Vec<Post> {
        let (near, far) = (self.line(), self.line() + 2.0 * self.axis);
        let left = self.axis;
        let [lower, upper] = self.reach;
        let under = self.level - self.rules.tread_thickness;
        let posts = if self.half {
            let (beside, last) = (self.apart - left, self.apart + left);
            vec![
                ("inner", near, left, lower),
                ("flight1", near, -left, lower),
                ("corner", far, -left, under),
                ("flight2", near, last, upper),
                ("inner2", near, beside, upper),
                ("corner2", far, last, under),
            ]
        } else {
            vec![
                ("inner", near, left, lower.max(upper)),
                ("flight1", near, -left, lower),
                ("corner", far, -left, under),
                ("flight2", far, left, upper),
            ]
        };
        let posts = posts.into_iter().map(|(name, x, y, reach)| Post {
            name,
            at: DVec2::new(x, y),
            top: match self.rules.post_above {
                Some(above) => self.level + above,
                None if reach > under => reach + OVER,
                None => under,
            },
        });
        posts.collect()
    }

    /// The posts at which the first flight ends and at which the second one begins, on the side to which the
    /// stair turns or on the other one.
    pub fn ends(&self, is_inner: bool) -> [&'static str; 2] {
        match (is_inner, self.half) {
            (true, false) => ["inner", "inner"],
            (true, true) => ["inner", "inner2"],
            (false, _) => ["flight1", "flight2"],
        }
    }

    /// The beams along which people could fall, on the same sides.
    pub fn sides(&self, is_inner: bool) -> Vec<Beam> {
        let mut beams = self.beams();
        beams.retain(|beam| match beam.name {
            "eye" => is_inner,
            "outer1" | "outer2" | "back" => !is_inner,
            _ => false,
        });
        beams
    }

    /// Between the posts, by their places in [`Landing::posts`].
    pub fn beams(&self) -> Vec<Beam> {
        let mut beams = vec![("flight1", [1, 0]), ("outer1", [1, 2])];
        if self.half {
            beams.extend([("flight2", [4, 3]), ("outer2", [5, 3]), ("back", [2, 5])]);
            // Posts that touch each other need none.
            if self.apart - 2.0 * self.axis > self.rules.post + 1.0 {
                beams.push(("eye", [0, 4]));
            }
        } else {
            beams.extend([("flight2", [0, 3]), ("outer2", [2, 3])]);
        }
        let beams = beams.into_iter();
        beams.map(|(name, posts)| Beam { name, posts }).collect()
    }

    /// The board: around the posts, with a tongue over the last riser of the first flight and one up to the
    /// first riser of the second.
    pub fn board(&self) -> Vec<DVec2> {
        let half = self.rules.width / 2.0;
        // A riser on a cut string stands on the board, any other one behind it.
        let tongue = match self.rules.strings {
            Strings::Closed => self.rules.nosing - self.front,
            Strings::Cut => 0.0,
        };
        let [low, high] = self.square();
        let (middle, _) = self.second();
        let first = [
            (low.x, half),
            (self.edge, half),
            (self.edge, -half),
            (low.x, -half),
        ];
        let mut corners = if self.half {
            let front = self.face - tongue;
            vec![
                (low.x, low.y),
                (high.x, low.y),
                (high.x, high.y),
                (low.x, high.y),
                (low.x, middle.y + half),
                (front, middle.y + half),
                (front, middle.y - half),
                (low.x, middle.y - half),
            ]
        } else {
            vec![
                (low.x, low.y),
                (high.x, low.y),
                (high.x, high.y),
                (middle.x + half, high.y),
                (middle.x + half, high.y + tongue),
                (middle.x - half, high.y + tongue),
                (middle.x - half, high.y),
                (low.x, high.y),
            ]
        };
        corners.extend(first);
        let mut corners: Vec<DVec2> = corners.into_iter().map(DVec2::from).collect();
        // Without nosing and risers a tongue has no length.
        corners.dedup_by(|a, b| a.distance(*b) < 1e-6);
        let is_closed = |ring: &[DVec2]| match ring {
            [first, .., last] => first.distance(*last) < 1e-6,
            _ => false,
        };
        if is_closed(&corners) {
            corners.pop();
        }
        corners
    }

    /// The board without its tongues: the lowest and the highest corner.
    pub fn square(&self) -> [DVec2; 2] {
        let across = if self.half {
            self.apart + self.side()
        } else {
            self.side()
        };
        let depth = 2.0 * self.axis + self.rules.post;
        [
            DVec2::new(self.face, -self.side()),
            DVec2::new(self.face + depth, across),
        ]
    }

    /// Where people walk on it, up to the first step behind it: the lowest and the highest corner.
    pub fn walk(&self) -> [DVec2; 2] {
        let half = self.rules.width / 2.0;
        let (middle, _) = self.second();
        let beside = if self.half { middle.y + half } else { middle.y };
        let far = self.line() + self.axis + half;
        [DVec2::new(self.front(), -half), DVec2::new(far, beside)]
    }

    /// All of it from its front edge on.
    pub fn whole(&self) -> [DVec2; 2] {
        let [low, high] = self.square();
        [DVec2::new(self.front(), low.y), high]
    }

    fn front(&self) -> f64 {
        if self.half {
            self.edge.min(self.second().0.x)
        } else {
            self.edge
        }
    }
}
