//! What a front end sees of the plans that are kept in the drawing. Everything is on the paper, in millimetres
//! from its lower left corner; the front end works nothing out itself.

use std::sync::Arc;

use crate::{Message, SheetImage, SheetText};

/// A plan of the drawing, without its picture.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DrawingView {
    pub id: u64,
    pub name: String,
    pub number: String,
    /// The paper, such as `A3`.
    pub paper: String,
    pub scale: f64,
    /// Which sheet of how many it is in its plan set. None without a set, or if it shows nothing.
    pub place: Option<[usize; 2]>,
    /// Why it shows nothing now, if it is in a set and sleeps there.
    pub asleep: Option<Message>,
}

/// Plans that belong together and are printed in this order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlanSetView {
    pub id: u64,
    pub name: String,
    /// The numbers of its plans.
    pub plans: Vec<u64>,
    /// What the building has and the set does not show. The command of the message leads on; without one it is
    /// `drawing.permit` with the number of the set.
    pub missing: Option<Message>,
    /// It holds sheets of single parts and nothing else.
    pub of_parts: bool,
}

/// The picture of a plan as far as it is there.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DrawingState {
    /// The newest picture, also while a newer one is worked out.
    pub sheet: Option<Arc<DrawnSheet>>,
    /// It is being worked out beside the window; ask again.
    pub is_working: bool,
    /// Why there is no picture of the present state.
    pub refused: Option<Message>,
}

/// A plan exactly as it is printed.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DrawnSheet {
    /// Another picture has another one.
    pub revision: u64,
    pub size: [f64; 2],
    /// In the order they are drawn, fillings first.
    pub fills: Vec<DrawnFill>,
    pub lines: Vec<DrawnLine>,
    pub texts: Vec<DrawnText>,
    pub images: Vec<SheetImage>,
    pub things: Vec<DrawnThing>,
    pub views: Vec<DrawnView>,
    /// What the user has to know, such as changes by hand whose part is gone.
    pub notices: Vec<Message>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DrawnFill {
    /// The outline of a convex face.
    pub points: Vec<[f64; 2]>,
    /// From 0 for black to 1 for white.
    pub grey: f64,
    pub thing: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DrawnLine {
    /// On paper, unless the line is highlighted.
    pub rgb: Option<[u8; 3]>,
    /// Of the pen.
    pub width: f64,
    /// Lengths of strokes and gaps; empty for a full line.
    pub pattern: &'static [f64],
    pub points: Vec<[f64; 2]>,
    /// Its place in [`DrawnSheet::things`].
    pub thing: Option<u32>,
    /// It shows an edge of the model, so points snap to it.
    pub is_edge: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DrawnText {
    pub text: SheetText,
    /// It runs from the bottom to the top.
    pub is_upright: bool,
    pub thing: Option<u32>,
}

/// Something on the sheet that can be chosen, moved or hidden as one.
#[derive(Debug, Clone, PartialEq)]
pub struct DrawnThing {
    /// It stays the same as long as the thing says the same of the same parts.
    pub key: String,
    /// In plain words, such as `Dimension chain below`.
    pub name: Message,
    /// The thing it goes along with: a value with its chain, a chain with its view.
    pub within: Option<u32>,
    /// The part in the model that it shows or measures.
    pub elements: Vec<u64>,
    pub low: [f64; 2],
    pub high: [f64; 2],
    /// How far it was moved by hand.
    pub moved: [f64; 2],
    /// Moved by hand itself. A view says nothing in `moved`, and has this also with a scale of its own.
    pub is_moved: bool,
    pub can_move: bool,
    /// It can be moved only along this line, of length one; none: anywhere.
    pub direction: Option<[f64; 2]>,
    pub can_hide: bool,
    /// Hidden by hand. It has no lines and texts then, but still its place, so that it can be brought back.
    pub is_hidden: bool,
    /// What somebody put there with the same number is chosen as one.
    pub group: Option<u64>,
    /// Somebody wrote its text and can change that.
    pub is_written: bool,
}

/// A number that a plan is to write.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DrawnNumber {
    /// In mm.
    Length(f64),
    /// The height of a point in the world.
    Height(f64),
    /// What a command about something round writes at one of this diameter in mm.
    Round(f64),
}

/// Something round that a view shows as a circle, such as a hole: on the paper.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DrawnCircle {
    pub middle: [f64; 2],
    /// 0 if only the middle can be told, because a bolt is drawn over the hole.
    pub radius: f64,
}

/// A piece of the length that a broken view shows, as of a long timber.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DrawnPiece {
    /// From where to where it goes in the world, in mm to the right of [`DrawnView::origin`].
    pub from: f64,
    pub to: f64,
    /// Where it begins on the paper, from the left edge of the sheet.
    pub at: f64,
}

/// A view on the sheet and how its paper belongs to the world.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DrawnView {
    /// The key of its thing.
    pub key: String,
    pub name: String,
    /// Millimetres of the world for one on the paper.
    pub scale: f64,
    /// The lower left and the upper right corner of what is seen of the parts.
    pub low: [f64; 2],
    pub high: [f64; 2],
    /// The point of the world that lies at `low`, on the plane through the origin of the world.
    pub origin: [f64; 3],
    /// Where right and up on the paper go in the world, both of length one.
    pub right: [f64; 3],
    pub up: [f64; 3],
    /// What it shows of the length if something is left out of that, from left to right. Else empty.
    pub pieces: Vec<DrawnPiece>,
    /// What is round in it, as far as it is drawn.
    pub circles: Vec<DrawnCircle>,
    /// Lines on the paper that are not drawn and that points snap to as well, such as the axis of a wall and the middle
    /// of an opening on a ground plan.
    pub guides: Vec<[[f64; 2]; 2]>,
    /// The openings of the walls on a ground plan, each by the lines of its two jambs through the wall.
    pub openings: Vec<[[[f64; 2]; 2]; 2]>,
    pub shows: ViewShows,
}

/// How a view of a plan is shown, for those who want to change it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ViewShows {
    /// Lengths can be read off it, so a piece of it can be drawn and a section be put into it.
    pub is_flat: bool,
    /// It belongs to the sheet of a single part, where the program says what a view shows.
    pub is_part: bool,
    /// Only a piece of it is drawn.
    pub is_piece: bool,
    /// It is a detail of another view.
    pub is_detail: bool,
    /// Something in it is cut.
    pub is_cut: bool,
    pub hidden: bool,
    pub numbers: bool,
    pub hatching: bool,
    /// `all`, `overall` or `none` as `drawing.view_edit` calls them.
    pub dimensions: &'static str,
    /// What of a wall it shows, as `drawing.view_edit` calls it; empty if that cannot be chosen.
    pub layers: &'static str,
    /// So many parts of the plan somebody left out here.
    pub left_out: usize,
    /// The keys of the views with which it is in line and which have the say over its place: to the right and left, and
    /// up and down.
    pub held_by: [Option<String>; 2],
}

/// How far something is from what goes from one place to another one.
fn beside(at: f64, from: f64, to: f64) -> f64 {
    (from - at).max(at - to).max(0.0)
}

impl DrawnView {
    /// How far to the right of the origin that is in the world what one sees at this place of the paper. Between two pieces
    /// there is nothing: the end of the nearer one counts.
    fn right_in_world(&self, x: f64) -> f64 {
        let [low, _] = self.low;
        let end = |own: &DrawnPiece| own.at + (own.to - own.from) / self.scale;
        let from = |own: &&DrawnPiece| beside(x, own.at, end(own));
        let pieces = self.pieces.iter();
        let nearest = pieces.min_by(|a, b| from(a).total_cmp(&from(b)));
        nearest.map_or((x - low) * self.scale, |own| {
            self.on_piece(own, own.from + (x - own.at) * self.scale)
        })
    }

    /// The same the other way round.
    fn right_on_paper(&self, right: f64, scale: f64) -> f64 {
        let [low, _] = self.low;
        let from = |own: &&DrawnPiece| beside(right, own.from, own.to);
        let pieces = self.pieces.iter();
        let nearest = pieces.min_by(|a, b| from(a).total_cmp(&from(b)));
        nearest.map_or(low + right / scale, |own| {
            own.at + (self.on_piece(own, right) - own.from) / scale
        })
    }

    /// No piece goes on into a break, but the outer ends do.
    fn on_piece(&self, own: &DrawnPiece, right: f64) -> f64 {
        let is_end = |end: Option<&DrawnPiece>| end == Some(own);
        let least = (!is_end(self.pieces.first())).then_some(own.from);
        let most = (!is_end(self.pieces.last())).then_some(own.to);
        let right = least.map_or(right, |least| right.max(least));
        most.map_or(right, |most| right.min(most))
    }

    /// The point on the plane of the view that is seen at this place of the paper.
    pub fn to_world(&self, place: [f64; 2]) -> [f64; 3] {
        let ([x, y], [_, low]) = (place, self.low);
        let (x, y) = (self.right_in_world(x), (y - low) * self.scale);
        let [ox, oy, oz] = self.origin;
        let ([rx, ry, rz], [ux, uy, uz]) = (self.right, self.up);
        [
            ox + rx * x + ux * y,
            oy + ry * x + uy * y,
            oz + rz * x + uz * y,
        ]
    }

    /// How far it is in the world from one place of the paper to another one, to the right and up.
    pub fn way(&self, from: [f64; 2], to: [f64; 2]) -> [f64; 2] {
        let ([from_x, from_y], [to_x, to_y]) = (from, to);
        let right = self.right_in_world(to_x) - self.right_in_world(from_x);
        [right, (to_y - from_y) * self.scale]
    }

    /// Where a point of the world is seen on the paper.
    pub fn to_paper(&self, point: [f64; 3]) -> [f64; 2] {
        let ([px, py, pz], [ox, oy, oz]) = (point, self.origin);
        let along = |[x, y, z]: [f64; 3]| (px - ox) * x + (py - oy) * y + (pz - oz) * z;
        let scale = if self.scale > 0.0 { self.scale } else { 1.0 };
        let [_, low] = self.low;
        [
            self.right_on_paper(along(self.right), scale),
            low + along(self.up) / scale,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A timber 5200 long at 1:10, whose stretch from 1500 to 3700 is left out, with 2.5 mm of paper for the break.
    #[test]
    fn a_broken_view_leaves_out_what_lies_in_the_break() {
        let piece = |from, to, at| DrawnPiece { from, to, at };
        let view = DrawnView {
            scale: 10.0,
            low: [40.0, 100.0],
            origin: [1000.0, 0.0, 50.0],
            right: [0.0, 1.0, 0.0],
            up: [0.0, 0.0, 1.0],
            pieces: vec![piece(0.0, 1500.0, 40.0), piece(3700.0, 5200.0, 192.5)],
            ..DrawnView::default()
        };
        // Along the timber, its place on the paper, and what is seen there.
        for (along, x, back) in [
            (200.0, 60.0, 200.0),
            (4900.0, 312.5, 4900.0),
            // The scale goes on beyond both ends.
            (-100.0, 30.0, -100.0),
            (5300.0, 352.5, 5300.0),
            // What is left out goes to the nearer side of the break.
            (1700.0, 190.0, 1500.0),
            (3500.0, 192.5, 3700.0),
        ] {
            let seen = view.to_paper([1000.0, along, 80.0]);
            assert!(near(&seen, &[x, 103.0]), "{along}: {seen:?}");
            let there = view.to_world(seen);
            assert!(near(&there, &[1000.0, back, 80.0]), "{along}: {there:?}");
        }
        assert!(near(
            &view.way([60.0, 100.0], [312.5, 103.0]),
            &[4700.0, 30.0]
        ));
        // On the break itself nothing is seen.
        for (x, back) in [(191.0, 1500.0), (191.5, 3700.0)] {
            let there = view.to_world([x, 100.0]);
            assert!(near(&there, &[1000.0, back, 50.0]), "{x}: {there:?}");
        }
    }

    fn near(a: &[f64], b: &[f64]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-9)
    }
}
