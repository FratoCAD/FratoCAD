//! Which views of a plan stand in line, and what that means for their places. In each line there is one view that has its
//! place for itself; the others name it and follow, however far a picture has grown to the left or down.

use frato_drawing::{Arrangement, Sheet, SheetView, ViewPlace, off_line};
use frato_geom::DVec2;

use super::stored::{Drawing, FARTHEST, Placed};

/// Views that the program put this close to a line are in it, in mm of the paper.
pub(super) const NEAR: f64 = 0.05;

/// The line that two views share.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Line {
    /// Equal places lie over each other.
    Plumb,
    /// Equal heights lie side by side.
    Level,
}

pub(super) const LINES: [Line; 2] = [Line::Plumb, Line::Level];

impl Line {
    pub(super) fn of<T>(self, [plumb, level]: [T; 2]) -> T {
        match self {
            Self::Plumb => plumb,
            Self::Level => level,
        }
    }

    /// The number that views in this line have in common.
    pub(super) fn number(self, at: DVec2) -> f64 {
        self.of([at.x, at.y])
    }

    /// A move of this length that takes the whole line along.
    pub(super) fn along(self, own: f64) -> DVec2 {
        self.of([DVec2::X, DVec2::Y]) * own
    }
}

impl Placed {
    pub(super) fn follows(&self, line: Line) -> Option<&str> {
        line.of([&self.under, &self.beside]).as_deref()
    }

    pub(super) fn follow(&mut self, line: Line, other: Option<String>) {
        *line.of([&mut self.under, &mut self.beside]) = other;
    }
}

/// A view as it stands on the paper at this scale and this place.
fn standing(stand: &SheetView, scale: f64, at: DVec2) -> SheetView {
    SheetView {
        scale,
        low: at,
        high: at + (stand.high - stand.low) / scale,
        ..stand.clone()
    }
}

impl Drawing {
    /// Where the views stand now. `stands` are those that show something, at full size.
    pub(super) fn arrangement(&self, stands: &[SheetView]) -> Arrangement {
        let views = self.shown_views().map(|view| ViewPlace {
            key: view.id.clone(),
            at: self.place_of(view, stands),
            scale: view.scale,
            is_bare: view.is_bare,
        });
        Arrangement {
            scale: self.scale,
            foot: self.foot,
            views: views.collect(),
        }
    }

    fn place_of(&self, view: &Placed, stands: &[SheetView]) -> DVec2 {
        let most = self.views.len();
        let [x, y] = LINES.map(|line| self.along(view, line, stands, most));
        DVec2::new(x, y)
    }

    /// The number of its place that it has in common with the others in this line. A file can say that views follow each
    /// other in a ring, so there are `most` steps.
    fn along(&self, view: &Placed, line: Line, stands: &[SheetView], most: usize) -> f64 {
        let own = line.number(DVec2::from_array(view.at));
        // A file can say that it stands anywhere.
        let own = || own.clamp(-FARTHEST, FARTHEST);
        let led = self.led(view, line, stands, most);
        led.filter(|at| at.abs() <= FARTHEST).unwrap_or_else(own)
    }

    /// Where the view that this one follows puts it, if both are seen and still have this line in common.
    fn led(&self, view: &Placed, line: Line, stands: &[SheetView], most: usize) -> Option<f64> {
        let stand = |id: &str| stands.iter().find(|own| own.key == id);
        let most = most.checked_sub(1)?;
        let other = self.view(view.follows(line)?).filter(|own| !own.away)?;
        let (a, b) = (stand(&other.id)?, stand(&view.id)?);
        let scale = |own: &Placed| own.scale.unwrap_or(self.scale);
        let a = standing(a, scale(other), DVec2::ZERO);
        let b = standing(b, scale(view), DVec2::ZERO);
        let off = line.of(off_line(&a, &b))?;
        Some(self.along(other, line, stands, most) - off)
    }

    /// The view that this one follows in a line now. One that would lie farther off than anything may comes loose.
    pub(super) fn held_by<'a>(
        &'a self,
        view: &'a Placed,
        line: Line,
        stands: &[SheetView],
    ) -> Option<&'a str> {
        let at = self.led(view, line, stands, self.views.len())?;
        view.follows(line).filter(|_| at.abs() <= FARTHEST)
    }

    /// The views that would lie too far off in their line.
    pub(super) fn too_far(&self, stands: &[SheetView]) -> Vec<&Placed> {
        let is_far = |view: &&Placed| {
            let mut all = LINES.iter();
            all.any(|line| {
                let led = self.led(view, *line, stands, self.views.len());
                led.is_some_and(|at| at.abs() > FARTHEST)
            })
        };
        self.shown_views().filter(is_far).collect()
    }

    /// All lines that hold now: the view that follows, the line and the view it follows.
    pub(super) fn held(&self, stands: &[SheetView]) -> Vec<(String, Line, String)> {
        let all = self.shown_views().flat_map(|view| {
            LINES.into_iter().filter_map(move |line| {
                let other = self.held_by(view, line, stands)?;
                Some((view.id.clone(), line, other.to_owned()))
            })
        });
        all.collect()
    }

    /// Links the views that a sheet shows in line.
    pub(super) fn put_in_line(&mut self, sheet: &Sheet) {
        let own = |view: &SheetView| self.view(&view.key).is_some_and(|own| !own.is_detail());
        let views: Vec<&SheetView> = sheet.views.iter().filter(|view| own(view)).collect();
        let mut links = Vec::new();
        for (at, view) in views.iter().enumerate() {
            for line in LINES {
                let mut before = views.iter().take(at);
                let other = before.find(|other| {
                    let off = off_line(other, view);
                    let is_same = off.iter().all(Option::is_some);
                    line.of(off).is_some_and(|off| off.abs() < NEAR) && !is_same
                });
                links.extend(other.map(|other| (view.key.clone(), line, other.key.clone())));
            }
        }
        for (key, line, other) in links {
            if let Some(view) = self.view_mut(&key) {
                view.follow(line, Some(other));
            }
        }
    }

    /// Writes down where the views stand that follow others, before anything about them changes.
    pub(super) fn settle(&mut self, sheet: &Sheet) {
        for shown in &sheet.views {
            if let Some(view) = self.view_mut(&shown.key) {
                view.at = shown.low.to_array();
            }
        }
    }

    /// Whether a view follows another one in a line, or one that does.
    pub(super) fn is_behind(&self, key: &str, other: &str, line: Line) -> bool {
        let mut own = Some(key);
        for _ in 0..=self.views.len() {
            if own == Some(other) {
                return true;
            }
            own = own
                .and_then(|own| self.view(own))
                .and_then(|view| view.follows(line));
        }
        false
    }

    /// The view that the others in this line follow now, the one with this key among them.
    pub(super) fn leader(&self, key: &str, line: Line, stands: &[SheetView]) -> String {
        let mut own = key;
        for _ in 0..self.views.len() {
            let view = self.view(own);
            match view.and_then(|view| self.held_by(view, line, stands)) {
                Some(other) => own = other,
                None => break,
            }
        }
        own.to_owned()
    }

    /// Takes a view out of its lines. Those that followed it follow the first of them from now on.
    pub(super) fn untie(&mut self, key: &str) {
        for line in LINES {
            let over = self.view(key).and_then(|view| view.follows(line));
            let mut over = over.map(str::to_owned);
            if let Some(view) = self.view_mut(key) {
                view.follow(line, None);
            }
            for view in &mut self.views {
                if view.follows(line) == Some(key) {
                    view.follow(line, over.clone());
                    over.get_or_insert_with(|| view.id.clone());
                }
            }
        }
    }

    /// Puts a view in line with the first others that show the same places over, under or beside it. False if there are
    /// none.
    pub(super) fn tie(&mut self, key: &str, sheet: &Sheet, stands: &[SheetView]) -> bool {
        self.untie(key);
        let Some(own) = sheet.views.iter().find(|view| view.key == key) else {
            return false;
        };
        let mut found = false;
        for line in LINES {
            let mut others = sheet.views.iter().filter(|view| view.key != key);
            let other = others.find(|other| {
                let off = off_line(other, own);
                let is_same = off.iter().all(Option::is_some);
                let is_detail = self.view(&other.key).is_some_and(Placed::is_detail);
                line.of(off).is_some() && !is_same && !is_detail
            });
            let leader = other.map(|other| self.leader(&other.key, line, stands));
            if let Some(view) = self.view_mut(key).filter(|_| leader.is_some()) {
                view.follow(line, leader);
                found = true;
            }
        }
        found
    }
}
