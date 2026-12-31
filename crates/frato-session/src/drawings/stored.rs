//! The plans as the document and the file hold them. What a file brings is read item by item: what makes no sense is left
//! out and counted, and what only a newer version knows is kept.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use frato_command::{CommandError, Message, plural};
use frato_drawing::{
    Arrangement, ByHand, MAX_VIEWS, OfRoom, Orientation, Paper, Sheet, Thing, ThingKind, Writing,
};
use frato_geom::{DVec2, OutlineWork};
use frato_timber::{ElementId, Model};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::anchor::{Anchor, On, Scene};
use super::fasteners::Look;
use super::kept::{Kept, give_back};
use super::of_part::PartLayout;
use super::own::{self, Kind, Own};
use super::pictures;
use super::plan_sets::PlanSet;
use super::shown::{Cut, Layer, Piece, Show};
use super::storey::{self, Storey};
use super::turned;
use super::words::kind_of;
use crate::doc::Doc;
use crate::named::Named;
use crate::params::MAX_KEY;
use crate::plan_sheets::added::OfWall;
use crate::plan_sheets::{Request, Scope, Stands};
use crate::sheets::{paper_key, paper_named};
use crate::tied::{MAX_POINTS, Mirrored, Place};

/// Most plans of one drawing.
pub(super) const MOST_DRAWINGS: usize = 2000;
/// As many 0.7.0 reads. It would open a drawing with more, leave the others out and lose them when it saves.
const MOST_OF_SEVENTH: usize = 500;
/// No plan has a higher number.
pub(super) const LAST: u64 = 100_000_000;
/// Most changes by hand on one plan.
pub(super) const MOST_CHANGES: usize = 10_000;
/// Most further keys of a change.
const MOST_ALSO: usize = 16;
/// The label of a row of fasteners knows more of them, so that it is found again whatever goes and wherever the row parts.
const MOST_IN_ROW: usize = 1_000;
/// Most further sources of one plan, and most views that it keeps places of, also of those that were taken away.
const MOST_SOURCES: usize = 60;
const MOST_VIEWS: usize = MAX_VIEWS + MOST_SOURCES;
/// Longest name and number of a plan, in characters.
pub(super) const MAX_NAME: usize = 200;
/// Nothing stands or is moved farther than this on the paper, in mm.
pub(super) const FARTHEST: f64 = 10_000.0;
/// No room is larger than this, in mm².
const MOST_AREA: f64 = 1e18;
/// The scales that can be asked for, as the number behind `1:`.
pub(super) const SCALES: std::ops::RangeInclusive<f64> = 1.0..=1000.0;

type Rest = BTreeMap<String, Value>;

/// The plans of a drawing in the order they were made.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Drawings {
    /// The highest number given so far. None is given twice.
    last: u64,
    items: Vec<Arc<Drawing>>,
    /// Which of them belong together, in the order they were made. They share the numbers of the plans.
    sets: Vec<PlanSet>,
    /// What a newer version keeps beside the plans.
    rest: Rest,
    moved_frames: MovedFrames,
}

/// Construction numbers for this edit only. They are not part of a plan or its file.
#[derive(Debug, Clone, Default)]
struct MovedFrames(BTreeSet<u64>);

impl PartialEq for MovedFrames {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// A plan that is kept: what it shows, how it lies on its paper, and what was changed by hand.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Drawing {
    pub id: u64,
    pub name: String,
    /// What the title block of the sheet of a permit calls it, as long as nobody gave it another name. On the sheet of a
    /// single part it is the number and the name of the part that its name follows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Its number, if somebody gave it one. Else it has that of what it shows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    /// A [`Request`] without the name, as it stands in the file: a newer version may say more in it.
    pub recipe: Value,
    /// What else it shows. The title block and the part list are about the first one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<Source>,
    /// As the parameter `paper` calls it.
    pub paper: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub upright: bool,
    /// 1 to this number.
    pub scale: f64,
    /// Somebody gave it, so it stays when the plan is laid out anew.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub scale_by_hand: bool,
    /// The height that the title block and the part list may take, in mm.
    #[serde(default)]
    pub foot: f64,
    #[serde(default)]
    pub views: Vec<Placed>,
    /// What the sheet of a single part has beside its views.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<PartLayout>,
    /// What was changed by hand, by the key of the thing.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub changes: BTreeMap<String, Change>,
    /// What somebody put there, in the order it was put.
    #[serde(
        default,
        skip_deserializing,
        skip_serializing_if = "Vec::is_empty",
        serialize_with = "own::write"
    )]
    pub own: Vec<Own>,
    /// The highest number given to one of them so far. None is given twice.
    #[serde(default, skip_serializing_if = "is_none_yet")]
    pub(super) last_own: u64,
    /// How lengths are written on it, where that is not as usual.
    #[serde(default, skip_serializing_if = "is_usual")]
    pub writing: Kept<Writing>,
    /// The fingerprint of what it was printed from last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub printed: Option<String>,
    /// Those of its sources then, by their numbers. They tell whether it was the parts that changed or only the views.
    /// Beside them stands that of the title block.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub printed_parts: BTreeMap<String, String>,
    #[serde(flatten)]
    pub rest: Rest,
}

/// A further source of a plan: other parts, or the same ones in another view.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Source {
    /// From 2 on, and never the one of another that was there. The keys of its views begin with it, see [`prefix`].
    pub id: u64,
    pub recipe: Value,
    #[serde(flatten)]
    pub rest: Rest,
}

/// What the keys of a source begin with. Those of the first one have nothing before them.
pub(super) fn prefix(source: u64) -> String {
    if source <= 1 {
        String::new()
    } else {
        format!("s{source}/")
    }
}

/// The source that a key belongs to, and what it is called there.
pub(super) fn source_of(key: &str) -> (u64, &str) {
    let own = key.strip_prefix('s').and_then(|rest| {
        let (id, rest) = rest.split_once('/')?;
        let id: u64 = id.parse().ok()?;
        (id > 1).then_some((id, rest))
    });
    own.unwrap_or((1, key))
}

/// The key of the view that a thing with this key belongs to.
pub(super) fn view_of(key: &str) -> &str {
    let (_, own) = source_of(key);
    let before = key.len() - own.len();
    let end = own.find('/').map_or(key.len(), |at| before + at);
    key.get(..end).unwrap_or(key)
}

/// A view, its place, and how it is shown.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Placed {
    pub id: String,
    /// What stood over it last, to name it when it is gone.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// The lower left corner of its picture on the paper, without its dimensions.
    pub at: [f64; 2],
    /// If it is not that of the plan.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<f64>,
    /// The places of single timbers are left out of it, because the scale would have been smaller with them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_bare: bool,
    /// Somebody gave it its place or its scale.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub by_hand: bool,
    /// The view over or under which it stands in line, so that equal places lie on one plumb line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub under: Option<String>,
    /// The view beside which it stands in line, so that equal heights lie on one level line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beside: Option<String>,
    /// The letter of its section or its detail, which it keeps for good. Without it the letters go by the alphabet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub letter: Option<String>,
    /// Somebody took it off the plan. Its letter stays its own, and it can come back.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub away: bool,
    #[serde(default, skip_serializing_if = "Show::is_plain")]
    pub show: Show,
    /// Only this piece of it is drawn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub piece: Option<Piece>,
    /// Where it is cut, if that hangs on a part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut: Option<Cut>,
    /// From where it sees its largest part, as it was when it came onto the plan. A piece and a section know it themselves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen_from: Option<Cut>,
    /// How it shows its fasteners, if not as the plan does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fasteners: Option<Look>,
    #[serde(flatten)]
    pub rest: Rest,
}

impl Placed {
    /// Whether it has a scale that somebody gave it or that makes a detail of it. It stays when the plan is laid out anew.
    pub fn keeps_scale(&self) -> bool {
        self.scale.is_some() && (self.by_hand || self.is_detail())
    }

    /// What stood over it last, or else its key.
    pub fn called(&self) -> &str {
        if self.name.is_empty() {
            &self.id
        } else {
            &self.name
        }
    }

    pub fn is_detail(&self) -> bool {
        self.piece.as_ref().is_some_and(|piece| piece.of.is_some())
    }

    /// What of it hangs on parts.
    pub fn hangs_on(&self) -> impl Iterator<Item = &Place> {
        let piece = self.piece.iter().map(|piece| &piece.at);
        piece.chain(self.cut.iter().map(|cut| &cut.at))
    }

    pub(super) fn other_layers(&self, doc: &Doc) -> BTreeSet<u64> {
        match self.show.layers {
            Some(Layer::Framing) => doc.other_layers(OfWall::Framing),
            Some(Layer::Outside) => doc.other_layers(OfWall::Outside),
            Some(Layer::Inside) => doc.other_layers(OfWall::Inside),
            None => BTreeSet::new(),
        }
    }

    fn let_go(&mut self, before: &Model, doc: &Doc, source: &BTreeSet<ElementId>) {
        let other = self.other_layers(doc);
        let parts = source
            .iter()
            .copied()
            .filter(|id| !self.show.without.contains(&id.0) && !other.contains(&id.0));
        if let Some(piece) = &mut self.piece {
            piece.let_go(before, doc, parts.clone());
        }
        for cut in self.cut.iter_mut().chain(&mut self.seen_from) {
            cut.let_go(before, doc, parts.clone());
        }
    }
}

/// What was changed by hand of one thing.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Change {
    /// How far it is moved to the right and up, in mm of the paper. With a room it is in mm of the building, so that it
    /// stays at its place in that at every scale.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub by: [f64; 2],
    /// The room that it belongs to, as that was when somebody changed it last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room: Option<OfRoom>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    /// Other keys under which the thing could be found.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<String>,
    /// Places that a dimension line of the program measures as well.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub add: Vec<Anchor>,
    /// Places that it leaves out.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub drop: Vec<Anchor>,
    /// How the fasteners of its joint are shown, if not as the view does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fasteners: Option<Look>,
    #[serde(flatten)]
    pub rest: Rest,
}

/// The one that all are, or none if they differ. Of nothing at all there is none to tell either.
fn one_of(mut all: impl Iterator<Item = f64>) -> Option<Option<f64>> {
    let first = all.next()?;
    Some(all.all(|own| own == first).then_some(first))
}

fn is_none_yet(last: &u64) -> bool {
    *last == 0
}

fn is_usual(writing: &Kept<Writing>) -> bool {
    *writing == Kept::default()
}

fn is_zero(by: &[f64; 2]) -> bool {
    *by == [0.0; 2]
}

pub(super) fn is_near(at: &[f64; 2]) -> bool {
    at.iter().all(|own| own.abs() <= FARTHEST)
}

/// The text in one line and not too long.
pub(super) fn one_line(text: &str) -> String {
    crate::project::one_line(text)
        .chars()
        .take(MAX_NAME)
        .collect()
}

/// Whether it stands for a row of things of which each has a key: it knows them all, wherever the row parts.
pub(super) fn is_row(thing: &Thing) -> bool {
    thing.kind == ThingKind::Fastening || thing.is_row
}

impl Change {
    pub fn says_nothing(&self) -> bool {
        is_zero(&self.by)
            && !self.hidden
            && !self.has_places()
            && self.fasteners.is_none()
            && self.rest.is_empty()
    }

    /// Whether the places of a dimension line were changed.
    pub fn has_places(&self) -> bool {
        !self.add.is_empty() || !self.drop.is_empty()
    }

    fn is_sound(&self) -> bool {
        let lists = [&self.add, &self.drop];
        let has_sound_room = self.room.as_ref().is_none_or(|room| {
            room.name.chars().count() <= MAX_NAME && (0.0..=MOST_AREA).contains(&room.area)
        });
        let far = if self.room.is_some() {
            FARTHEST * SCALES.end()
        } else {
            FARTHEST
        };
        has_sound_room
            && self.by.iter().all(|own| own.abs() <= far)
            && lists
                .iter()
                .all(|list| list.len() <= MAX_POINTS && list.iter().all(|own| own.is_sound()))
    }
}

impl Drawing {
    /// Points whose numbers an older writer must not give away, including changes to automatic chains.
    fn anchors(&self) -> impl Iterator<Item = &Anchor> {
        let places = self.own.iter().flat_map(|own| own.kind.places());
        let changes = self
            .changes
            .values()
            .flat_map(|own| own.add.iter().chain(&own.drop));
        places.chain(changes)
    }

    /// A plan as it was drawn first. Its number is given when it goes into the drawing.
    pub fn of(request: &Request, sheet: &Sheet, paper: Paper) -> Option<Self> {
        let recipe = recipe_of(request)?;
        let mut own = Self {
            id: 0,
            name: one_line(&request.name),
            title: None,
            number: None,
            recipe,
            sources: Vec::new(),
            paper: String::new(),
            upright: false,
            scale: 1.0,
            scale_by_hand: false,
            foot: 0.0,
            views: Vec::new(),
            part: None,
            changes: BTreeMap::new(),
            own: Vec::new(),
            last_own: 0,
            writing: Kept::default(),
            printed: None,
            printed_parts: BTreeMap::new(),
            rest: Rest::new(),
        };
        own.lay_out_as(sheet, paper, None);
        Some(own)
    }

    /// The sheet that these plans share.
    pub fn of_several(requests: &[&Request], sheet: &Sheet, paper: Paper) -> Option<Self> {
        let (first, others) = requests.split_first()?;
        let sources = (2..).zip(others).map(|(id, request)| {
            let recipe = recipe_of(request)?;
            let rest = Rest::new();
            Some(Source { id, recipe, rest })
        });
        Some(Self {
            sources: sources.collect::<Option<_>>()?,
            ..Self::of(first, sheet, paper)?
        })
    }

    /// Takes over how a sheet lies and where its views stand, instead of all that was arranged before.
    /// Its scale is the one that the sheet names, unless another one is wanted.
    pub fn lay_out_as(&mut self, sheet: &Sheet, paper: Paper, scale: Option<f64>) {
        let arrangement = Arrangement::of(sheet);
        let arrangement = match scale {
            Some(scale) => arrangement.on_scale(scale),
            None => arrangement,
        };
        paper_key(paper).clone_into(&mut self.paper);
        self.upright = sheet.size.y > sheet.size.x;
        let is_new = self.scale != arrangement.scale;
        self.scale = arrangement.scale;
        self.foot = arrangement.foot;
        let old = std::mem::take(&mut self.views);
        let views = arrangement.views.into_iter().map(|view| {
            let known = old.iter().find(|own| own.id == view.key);
            // One that somebody gave stays its own, even if the plan has the same just now.
            let own = known.filter(|own| own.keeps_scale());
            Placed {
                name: name_of(sheet, &view.key),
                id: view.key,
                at: view.at.to_array(),
                scale: view.scale.or(own.and_then(|own| own.scale)),
                is_bare: view.is_bare,
                by_hand: own.is_some_and(|own| own.by_hand),
                under: None,
                beside: None,
                ..known.cloned().unwrap_or_default()
            }
        });
        self.views = views.collect();
        self.lie_as_part(sheet);
        self.put_in_line(sheet);
        // A view that shows nothing just now keeps its place for the day it does.
        // On the sheet of a part one without room is left out, else it would lie over the others.
        let is_part = self.part_shown().is_some();
        let gone = old.into_iter().filter(|own| self.view(&own.id).is_none());
        let mut gone: Vec<Placed> = gone.filter(|own| !is_part || own.away).collect();
        for view in gone.iter_mut().filter(|view| is_new && !view.keeps_scale()) {
            // It takes the new scale as the others do.
            view.scale = None;
        }
        self.views.extend(gone);
    }

    /// Gives the plan another scale. Every view keeps the one it is drawn at, also one that is hidden, shows nothing just now
    /// or was taken away.
    pub(super) fn on_scale(&mut self, scale: f64) {
        for view in &mut self.views {
            // What somebody gave stays its own, even if the plan has the same just now.
            let keeps = view.keeps_scale();
            let drawn = view.scale.unwrap_or(self.scale);
            view.scale = Some(drawn).filter(|drawn| keeps || *drawn != scale);
        }
        self.scale = scale;
    }

    /// The scales of the views that are on the plan and not hidden, and whether each is a detail.
    fn scales(&self, shows: impl Fn(&Placed) -> bool) -> Vec<(f64, bool)> {
        let is_hidden = |view: &Placed| self.changes.get(&view.id).is_some_and(|own| own.hidden);
        let shown = self.shown_views().filter(|view| !is_hidden(view));
        let shown = shown.filter(|view| shows(view));
        let scale = |view: &Placed| view.scale.unwrap_or(self.scale);
        shown.map(|view| (scale(view), view.is_detail())).collect()
    }

    /// The scale of all its views, if it is the same. Whether some of them show nothing just now does not matter then.
    pub fn only_scale(&self) -> Option<f64> {
        one_of(self.scales(|_| true).into_iter().map(|(scale, _)| scale))
            .unwrap_or(Some(self.scale))
    }

    /// The scale that its sheet names if these views show something, as far as that can be told without drawing it: none if
    /// it goes by which of them is the largest on the paper.
    pub fn scale_with(&self, shows: impl Fn(&Placed) -> bool) -> Option<f64> {
        let (details, mut views): (Vec<_>, Vec<_>) = self
            .scales(shows)
            .into_iter()
            .partition(|(_, is_detail)| *is_detail);
        if views.is_empty() {
            views = details;
        }
        if views.iter().any(|(scale, _)| *scale == self.scale) {
            return Some(self.scale);
        }
        one_of(views.into_iter().map(|(scale, _)| scale)).unwrap_or(Some(self.scale))
    }

    /// What it shows; none if only a newer version can tell.
    pub fn request(&self) -> Option<Request> {
        self.request_of(&self.recipe)
    }

    fn request_of(&self, recipe: &Value) -> Option<Request> {
        let mut request = request_in(recipe)?;
        // A plan of a permit has its own name, whatever the sheet is called.
        if request.permit.is_none() {
            request.name.clone_from(&self.name);
        }
        Some(request)
    }

    /// What all its sources show, as it stands in the file, by their numbers.
    pub fn recipes(&self) -> impl Iterator<Item = (u64, &Value)> {
        let further = self.sources.iter().map(|own| (own.id, &own.recipe));
        std::iter::once((1, &self.recipe)).chain(further)
    }

    pub fn recipes_mut(&mut self) -> impl Iterator<Item = (u64, &mut Value)> {
        let further = self.sources.iter_mut();
        let further = further.map(|own| (own.id, &mut own.recipe));
        std::iter::once((1, &mut self.recipe)).chain(further)
    }

    /// What one of its further sources shows, cut where that place is now.
    pub fn request_from(&self, source: u64, model: &Model) -> Option<Request> {
        let own = self.sources.iter().find(|own| own.id == source)?;
        let mut request = self.request_of(&own.recipe)?;
        let begins = prefix(source);
        let mut views = self.views.iter().filter(|own| own.id.starts_with(&begins));
        let cut = views.find_map(|view| view.cut.as_ref());
        if let Some((at, toward)) = cut.and_then(|cut| cut.now(model)) {
            request.cut_at(at, toward);
        }
        Some(request)
    }

    /// What the view of a further source is called.
    pub fn name_of_source(&self, source: u64) -> String {
        let begins = prefix(source);
        let mut views = self.shown_views();
        let view = views.find(|view| view.id.starts_with(&begins));
        view.map(|view| view.called().to_owned())
            .unwrap_or_default()
    }

    /// The further sources of which a view is on the plan.
    pub fn shown_sources(&self) -> Vec<u64> {
        let further = self.sources.iter().map(|own| own.id).filter(|id| {
            let begins = prefix(*id);
            let mut views = self.shown_views();
            views.any(|view| view.id.starts_with(&begins))
        });
        further.collect()
    }

    /// Takes in a further source and gives it a number.
    pub fn add_source(&mut self, request: &Request) -> Option<u64> {
        if self.sources.len() >= MOST_SOURCES {
            // Of those that were taken away the oldest one goes for good.
            let shown = self.shown_sources();
            let mut all = self.sources.iter().map(|own| own.id);
            let old = all.find(|id| !shown.contains(id))?;
            let begins = prefix(old);
            self.sources.retain(|own| own.id != old);
            self.views.retain(|own| !own.id.starts_with(&begins));
            self.own.retain(|own| !own.view.starts_with(&begins));
            let left: BTreeSet<u64> = self.own.iter().map(|own| own.id).collect();
            self.changes.retain(|key, _| {
                let is_left = own::id_in(key).is_none_or(|id| left.contains(&id));
                is_left && !key.starts_with(&begins)
            });
        }
        // A view or a change can be left of a source that nobody can read any more.
        let things = self.own.iter().map(|own| own.view.as_str());
        let views = self.views.iter().map(|own| own.id.as_str());
        let views = views.chain(things).map(|key| source_of(key).0);
        let changes = self.changes.keys().map(|key| source_of(key).0);
        let sources = self.sources.iter().map(|own| own.id);
        let used: BTreeSet<u64> = sources.chain(views).chain(changes).collect();
        let next = used.last().copied().unwrap_or(1).max(1);
        let next = next.checked_add(1).filter(|id| *id <= LAST);
        let id = next.or_else(|| (2..=LAST).find(|id| !used.contains(id)))?;
        self.sources.push(Source {
            id,
            recipe: recipe_of(request)?,
            rest: Rest::new(),
        });
        Some(id)
    }

    /// Whether a source was made for this, whatever stood there then. Its number is that of the plan.
    pub fn is_like(&self, source: u64, request: &Request) -> bool {
        let bare = |mut recipe: Value| {
            if let Some(recipe) = recipe.as_object_mut() {
                recipe.remove("stands");
                recipe.remove(storey::HELD);
                recipe.remove(turned::LIES);
            }
            recipe
        };
        let Some(wanted) = recipe_of(request).map(bare) else {
            return false;
        };
        let mut own = self.sources.iter().filter(|own| own.id == source);
        own.any(|own| bare(own.recipe.clone()) == wanted)
    }

    /// Makes a source show something else.
    pub fn say_anew(&mut self, source: u64, request: &Request) {
        let own = self.sources.iter_mut().find(|own| own.id == source);
        if let Some((own, recipe)) = own.zip(recipe_of(request)) {
            own.recipe = recipe;
        }
    }

    /// The views that are on the plan.
    pub fn shown_views(&self) -> impl Iterator<Item = &Placed> {
        self.views.iter().filter(|view| !view.away)
    }

    /// Changes one value of what it shows and leaves the others alone.
    pub fn say(&mut self, name: &str, value: bool) {
        let sources = self.sources.iter_mut().map(|own| &mut own.recipe);
        for recipe in std::iter::once(&mut self.recipe).chain(sources) {
            if let Some(recipe) = recipe.as_object_mut() {
                recipe.insert(name.to_owned(), Value::Bool(value));
            }
        }
    }

    /// The same for what it says of its fasteners.
    pub fn say_of_fasteners(&mut self, name: &str, value: impl Serialize) {
        let Ok(value) = serde_json::to_value(value) else {
            return;
        };
        let sources = self.sources.iter_mut().map(|own| &mut own.recipe);
        for recipe in std::iter::once(&mut self.recipe).chain(sources) {
            let own = recipe.as_object_mut().map(|recipe| {
                let own = recipe.entry("fasteners");
                own.or_insert_with(|| Value::Object(serde_json::Map::new()))
            });
            if let Some(own) = own.and_then(Value::as_object_mut) {
                own.insert(name.to_owned(), value.clone());
            }
        }
    }

    /// What it is laid out for from now on.
    pub fn stand_on(&mut self, source: u64, stands: &Stands) {
        let further = self.sources.iter_mut().find(|own| own.id == source);
        let recipe = match (source, further) {
            (1, _) => &mut self.recipe,
            (_, Some(own)) => &mut own.recipe,
            _ => return,
        };
        let stands = serde_json::to_value(stands).ok();
        if let Some((recipe, stands)) = recipe.as_object_mut().zip(stands) {
            recipe.insert("stands".to_owned(), stands);
        }
    }

    /// Forgets where somebody put a view that shows nothing just now. Nobody knows where the program puts it, so the next
    /// layout does. What else was set for it stays.
    pub fn forget_place(&mut self, id: &str) {
        let Some(view) = self.view_mut(id) else {
            return;
        };
        view.by_hand = false;
        let is_only_place = view.show.is_plain()
            && view.letter.is_none()
            && view.piece.is_none()
            && view.cut.is_none()
            && view.fasteners.is_none()
            && !view.away;
        if is_only_place && source_of(id).0 == 1 {
            self.untie(id);
            self.views.retain(|own| own.id != id);
        }
    }

    /// How many changes there are, and views that somebody placed or whose fasteners they chose.
    pub fn count_by_hand(&self) -> usize {
        let views = self.shown_views();
        let views = views.filter(|view| view.by_hand || view.fasteners.is_some());
        self.changes.len() + views.count()
    }

    pub fn paper(&self) -> Paper {
        paper_named(&self.paper).unwrap_or(Paper::A3)
    }

    /// Width and height of its paper as it lies.
    pub fn size(&self) -> DVec2 {
        let size = self.paper().size();
        if self.upright {
            DVec2::new(size.y, size.x)
        } else {
            size
        }
    }

    pub fn orientation(&self) -> Orientation {
        if self.upright {
            Orientation::Upright
        } else {
            Orientation::Landscape
        }
    }

    /// How many mm of what is measured one of a change in a view is.
    pub(super) fn measure_of(&self, key: &str, room: Option<&OfRoom>) -> f64 {
        let view = self.view(view_of(key));
        let scale = view.and_then(|view| view.scale).unwrap_or(self.scale);
        if room.is_some() { scale } else { 1.0 }
    }

    /// How far a change moves its thing on the paper, in mm.
    pub(super) fn moved(&self, key: &str, change: &Change) -> DVec2 {
        let by = DVec2::from_array(change.by) / self.measure_of(key, change.room.as_ref());
        by.max(DVec2::splat(-FARTHEST)).min(DVec2::splat(FARTHEST))
    }

    /// What one of its sources shows, as it stands in the file.
    pub(super) fn recipe_of(&self, source: u64) -> Option<&Value> {
        if source == 1 {
            return Some(&self.recipe);
        }
        let own = self.sources.iter().find(|own| own.id == source);
        own.map(|own| &own.recipe)
    }

    pub(super) fn recipe_mut(&mut self, source: u64) -> Option<&mut Value> {
        if source == 1 {
            return Some(&mut self.recipe);
        }
        let own = self.sources.iter_mut().find(|own| own.id == source);
        own.map(|own| &mut own.recipe)
    }

    /// The changes in the order of their keys, which is that of [`Thing::change`] and [`Sheet::asleep`].
    pub(super) fn by_hand<'a>(&'a self, scene: impl Fn(&'a str) -> Scene<'a>) -> Vec<ByHand> {
        let all = self.changes.iter().map(|(key, change)| {
            // A place whose part is gone, or whose hole cannot be seen, sleeps until that is back.
            let scene = scene(view_of(key));
            let now = |places: &[Anchor]| {
                let places = places.iter().filter_map(|own| own.now(scene).ok());
                places.collect()
            };
            ByHand {
                key: key.clone(),
                also: change.also.clone(),
                area: change.room.as_ref().map(|room| room.area),
                by: self.moved(key, change),
                is_hidden: change.hidden,
                add: now(&change.add),
                drop: now(&change.drop),
            }
        });
        all.collect()
    }

    /// Whether there are places and numbers left for so many more things put there by hand.
    pub fn takes(&self, more: usize) -> bool {
        self.own.len().saturating_add(more) <= own::MOST_OWN
            && own::has_numbers_after(self.last_own, more)
    }

    /// The next thing gets a higher number than this one.
    pub fn count_on_from(&mut self, last: u64) {
        self.last_own = self.last_own.max(last);
    }

    /// The highest number that a thing had so far.
    pub fn last_own(&self) -> u64 {
        self.last_own
    }

    /// Puts something on the plan and gives it a number. None if the plan takes no more, or could not be read again.
    pub fn put_own(&mut self, view: &str, kind: Kind) -> Option<u64> {
        if !self.takes(1) {
            return None;
        }
        self.last_own += 1;
        self.own.push(Own::new(self.last_own, view, kind));
        Some(self.last_own)
    }

    pub fn own_mut(&mut self, id: u64) -> Option<&mut Own> {
        self.own.iter_mut().find(|own| own.id == id)
    }

    /// Takes something off the plan that somebody put there, with what was changed on it. False if it is not there.
    pub fn remove_own(&mut self, id: u64) -> bool {
        let count = self.own.len();
        self.own.retain(|own| own.id != id);
        self.changes.retain(|key, _| own::id_in(key) != Some(id));
        self.own.len() < count
    }

    /// Gives the things their pictures. Those without one go, and it says how many.
    fn find_pictures(&mut self, all: &pictures::Kept) -> usize {
        own::give_pictures(&mut self.own, all)
    }

    pub fn view(&self, id: &str) -> Option<&Placed> {
        self.views.iter().find(|view| view.id == id)
    }

    pub fn view_mut(&mut self, id: &str) -> Option<&mut Placed> {
        self.views.iter_mut().find(|view| view.id == id)
    }

    /// Changes what is kept of one of these things. `old` is the key under which that is so far. A change that says nothing goes.
    pub fn change(
        &mut self,
        (things, thing): (&[Thing], &Thing),
        old: Option<&str>,
        work: impl FnOnce(&mut Change),
    ) {
        let is_row = is_row(thing);
        let mut own = if is_row {
            self.take_row(things, thing)
        } else {
            let own = old.and_then(|old| self.changes.remove(old));
            own.unwrap_or_default()
        };
        // The words of a stair can come into a room or out of it, and then the move counts in the other measure.
        let [was, is] =
            [own.room.as_ref(), thing.room.as_ref()].map(|room| self.measure_of(&thing.key, room));
        if was != is {
            own.by = (DVec2::from_array(own.by) * is / was).to_array();
        }
        work(&mut own);
        if own.says_nothing() {
            return;
        }
        // What a row knew and is not to be seen now stays known.
        let before = std::mem::take(&mut own.also);
        let before = before.iter().filter(|_| is_row);
        let also = thing.also.iter().chain(before);
        let also = also.filter(|key| key.chars().count() <= MAX_KEY);
        own.also = if is_row {
            let also: Vec<&String> = also.collect();
            let step = also.len().div_ceil(MOST_IN_ROW).max(1);
            also.into_iter().step_by(step).cloned().collect()
        } else {
            also.take(MOST_ALSO).cloned().collect()
        };
        own.room = thing.room.as_ref().map(|room| OfRoom {
            name: one_line(&room.name),
            area: room.area,
        });
        self.changes.insert(thing.key.clone(), own);
    }

    /// The keys of the changes that a thing has, in the order in which they count: the label of a row of fasteners has all
    /// that know any of these, any other thing the one under `old`.
    pub fn changes_of(&self, thing: &Thing, old: Option<&str>) -> Vec<&str> {
        if !is_row(thing) {
            let old = old.and_then(|old| self.changes.get_key_value(old));
            return old.map(|(key, _)| key.as_str()).into_iter().collect();
        }
        let keys: BTreeSet<&str> = thing.keys().collect();
        let all = self.changes.iter().filter(|(key, own)| {
            let mut known = std::iter::once(*key).chain(&own.also);
            known.any(|key| keys.contains(key.as_str()))
        });
        all.map(|(key, _)| key.as_str()).collect()
    }

    /// Takes out what is kept of the label of a row of fasteners. Another row that follows the same change keeps it. In
    /// `also` stands what no row on the sheet has now.
    fn take_row(&mut self, things: &[Thing], thing: &Thing) -> Change {
        let own_keys: BTreeSet<&str> = thing.keys().collect();
        let others = things
            .iter()
            .filter(|other| is_row(other) && other.key != thing.key);
        let others: BTreeSet<&str> = others.flat_map(Thing::keys).collect();
        let known = self.changes_of(thing, None);
        let known: Vec<String> = known.into_iter().map(str::to_owned).collect();
        let first = known.first().and_then(|key| self.changes.get(key));
        let mut whole = first.cloned().unwrap_or_default();
        whole.also.clear();
        for key in known {
            let Some(mut own) = self.changes.remove(&key) else {
                continue;
            };
            whole.hidden |= own.hidden;
            if whole.by == [0.0; 2] {
                whole.by = own.by;
            }
            let keys = std::iter::once(key).chain(std::mem::take(&mut own.also));
            let keys = keys.filter(|key| !own_keys.contains(key.as_str()));
            let (left, gone): (Vec<String>, Vec<String>) =
                keys.partition(|key| others.contains(key.as_str()));
            whole.also.extend(gone);
            let mut left = left.into_iter();
            if let Some(first) = left.find(|key| !self.changes.contains_key(key)) {
                own.also = left.collect();
                self.changes.insert(first, own);
            }
        }
        whole
    }

    /// The plan as far as it makes sense, and how much of it does not.
    /// `work` is what is left for checking faces.
    fn from_file(value: &Value, work: &mut OutlineWork) -> Option<(Self, usize)> {
        let all = value.as_object()?;
        let [views, changes, sources] = ["views", "changes", "sources"].map(|name| all.get(name));
        // These are read one by one below, and only as much of them as belongs there.
        let is_whole = |key: &str| {
            let pieces = [
                "views", "changes", "sources", "own", "last_own", "writing", "part",
            ];
            !pieces.contains(&key)
        };
        let map = all.iter().filter(|(key, _)| is_whole(key));
        let map = map.map(|(key, own)| (key.clone(), own.clone()));
        let mut own: Self = serde_json::from_value(Value::Object(map.collect())).ok()?;
        if !(1..=LAST).contains(&own.id) || !is_recipe(&own.recipe) {
            return None;
        }
        own.name = one_line(&own.name);
        own.title = own.title.map(|title| one_line(&title));
        own.number = own.number.map(|number| one_line(&number));
        let mut lost = 0;
        if paper_named(&own.paper).is_none() {
            paper_key(Paper::A3).clone_into(&mut own.paper);
            lost += 1;
        }
        // A scale that is no number is none of these.
        if !SCALES.contains(&own.scale) {
            own.scale = own.scale.max(*SCALES.start()).min(*SCALES.end());
            lost += 1;
        }
        if !(0.0..=FARTHEST).contains(&own.foot) {
            own.foot = own.foot.clamp(0.0, FARTHEST);
            lost += 1;
        }
        let is_print = |print: &String| print.len() <= 64;
        // Besides the sources the title block.
        let has_prints = own.printed_parts.len() <= MOST_SOURCES + 2
            && own.printed_parts.keys().all(is_print)
            && own.printed_parts.values().all(is_print);
        if !(own.printed.as_ref().is_none_or(is_print) && has_prints) {
            (own.printed, own.printed_parts) = (None, BTreeMap::new());
            lost += 1;
        }
        if let Some(part) = all.get("part").filter(|part| !part.is_null()) {
            own.part = PartLayout::from_file(part);
            lost += usize::from(own.part.is_none());
        }
        if let Some(writing) = all.get("writing") {
            let writing = Kept::<Writing>::deserialize(writing).ok();
            match writing.filter(|own| own::is_sound_writing(own)) {
                Some(writing) => own.writing = writing,
                None => lost += 1,
            }
        }
        let things = own::read(all.get("own"), all.get("last_own"), work);
        (own.own, own.last_own) = (things.0, things.1);
        lost += things.2;
        lost += usize::from(is_no(views, Value::is_array));
        lost += usize::from(is_no(changes, Value::is_object));
        lost += usize::from(is_no(sources, Value::is_array));

        let sources = sources.and_then(Value::as_array);
        let mut asked = asked_views(&own.recipe);
        for item in sources.into_iter().flatten() {
            let source = Source::deserialize(item).ok().filter(|source| {
                let is_new = own.sources.iter().all(|old| old.id != source.id);
                is_new && (2..=LAST).contains(&source.id) && is_recipe(&source.recipe)
            });
            // Together they ask for no more views than a plan has, and one for each that was added.
            let source = source.filter(|source| {
                let all = asked + asked_views(&source.recipe);
                own.sources.len() < MOST_SOURCES && all <= MOST_VIEWS
            });
            match source {
                Some(source) => {
                    asked += asked_views(&source.recipe);
                    own.sources.push(source);
                }
                None => lost += 1,
            }
        }
        let views = views.and_then(Value::as_array);
        let mut known = BTreeSet::new();
        for item in views.into_iter().flatten() {
            let view = Placed::deserialize(item).ok().filter(|view| {
                let is_sound = view.scale.is_none_or(|scale| SCALES.contains(&scale));
                let is_named = !view.id.is_empty() && view.id.chars().count() <= MAX_KEY;
                let is_whole = view.show.is_sound()
                    && view.piece.as_ref().is_none_or(Piece::is_sound)
                    && [&view.cut, &view.seen_from]
                        .into_iter()
                        .flatten()
                        .all(Cut::is_sound);
                is_sound && is_named && is_whole && is_near(&view.at)
            });
            let view = view.filter(|view| {
                let has_room = view.away || own.shown_views().count() < MAX_VIEWS;
                has_room && own.views.len() < MOST_VIEWS
            });
            match view.filter(|view| known.insert(view.id.clone())) {
                Some(view) => own.views.push(Placed {
                    name: one_line(&view.name),
                    letter: view.letter.map(|letter| one_line(&letter)),
                    ..view
                }),
                None => lost += 1,
            }
        }
        let changes = changes.and_then(Value::as_object);
        // There a chain is known by all that it measures.
        let is_part = own.part_shown().is_some();
        for (key, item) in changes.into_iter().flatten() {
            let is_long = |name: &str| own::is_too_long(item.get(name));
            let fits = key.chars().count() <= MAX_KEY && own.changes.len() < MOST_CHANGES;
            let fits = fits && !is_long("add") && !is_long("drop");
            let change = fits.then(|| Change::deserialize(item).ok()).flatten();
            match change.filter(Change::is_sound) {
                Some(mut change) => {
                    let all = change.also.len();
                    change.also.retain(|key| key.chars().count() <= MAX_KEY);
                    let is_row = is_part || kind_of(key) == ThingKind::Fastening;
                    change
                        .also
                        .truncate(if is_row { MOST_IN_ROW } else { MOST_ALSO });
                    lost += usize::from(change.also.len() < all);
                    own.changes.insert(key.clone(), change);
                }
                None => lost += 1,
            }
        }
        // What is kept of a thing that is gone must not fall to a new one.
        let numbers = own.changes.keys().filter_map(|key| own::id_in(key));
        let highest = numbers.filter(|id| *id <= LAST).max();
        own.last_own = own.last_own.max(highest.unwrap_or_default());
        Some((own, lost))
    }
}

/// What a plan is asked for, as it is kept. The name is that of the plan.
fn recipe_of(request: &Request) -> Option<Value> {
    let mut recipe = serde_json::to_value(request).ok()?;
    recipe.as_object_mut()?.remove("name");
    Some(recipe)
}

fn explicit_ids(recipe: &Value) -> Option<&[Value]> {
    if recipe.pointer("/scope/by")?.as_str()? != "ids" {
        return None;
    }
    Some(recipe.pointer("/scope/of")?.as_array()?.as_slice())
}

impl Doc {
    pub(crate) fn plans_follow_split(
        &mut self,
        pieces: &BTreeMap<ElementId, Vec<ElementId>>,
        notes: &mut Vec<Message>,
    ) -> Result<(), CommandError> {
        self.copy_marks(
            None,
            pieces
                .iter()
                .flat_map(|(&old, new)| new.iter().map(move |&id| (old, id))),
        );
        let owners = self.constructions.owners();
        let constructions: BTreeSet<_> = pieces
            .iter()
            .filter(|(_, parts)| parts.len() > 1)
            .filter_map(|(id, _)| owners.get(id).map(|owner| owner.0))
            .collect();
        for drawing in self.drawings.iter() {
            if drawing.recipes().any(|(_, recipe)| {
                recipe.pointer("/scope/by").and_then(Value::as_str) == Some("construction")
                    && recipe
                        .pointer("/scope/of")
                        .and_then(Value::as_u64)
                        .is_some_and(|id| constructions.contains(&id))
            }) {
                let (id, name) = (drawing.id, &drawing.name);
                notes.push(Message::new(
                    format!("Plan {id} “{name}” does not show the new pieces in its construction view. Select them and add a view with planview top selected=yes."),
                    format!("Plan {id} „{name}“ zeigt die neuen Stücke nicht in seiner Konstruktionsansicht. Wähle sie im Modell und hole sie mit „+ Ansicht“ auf den Plan."),
                ));
            }
        }
        self.drawings.follow_split(pieces)
    }
}

/// What a recipe asks for. The name is empty but for a plan of a permit, which is called after what it shows.
pub(super) fn request_in(recipe: &Value) -> Option<Request> {
    let mut map = recipe.as_object()?.clone();
    map.insert("name".to_owned(), Value::from(""));
    map.entry("number").or_insert_with(|| Value::from(""));
    let mut request = Request::deserialize(Value::Object(map)).ok()?;
    if let Some(ask) = &request.permit {
        request.name = match (storey::title_held(recipe), &request.scope) {
            (Some(title), _) if ask.kind().is_ground() => title,
            (_, Scope::Storey(name)) => ask.name(Some(name), request.german),
            _ => ask.name(None, request.german),
        };
    }
    Some(request)
}

/// Whether a plan can be asked for this. Each view in it can be a whole set, and no sheet has more than so many.
fn is_recipe(value: &Value) -> bool {
    let asked = value.get("views").and_then(Value::as_array);
    value.is_object() && asked.is_none_or(|views| views.len() <= MAX_VIEWS)
}

/// How many views or sets of views a recipe asks for.
fn asked_views(recipe: &Value) -> usize {
    let views = recipe.get("views").and_then(Value::as_array);
    views.map_or(1, |views| views.len().max(1))
}

/// Whether something stands there, but not of the kind that belongs there.
pub(super) fn is_no(value: Option<&Value>, kind: impl Fn(&Value) -> bool) -> bool {
    value.is_some_and(|value| !value.is_null() && !kind(value))
}

/// What stands over a view of a sheet.
fn name_of(sheet: &Sheet, key: &str) -> String {
    let view = sheet.views.iter().find(|view| view.key == key);
    view.map(|view| one_line(&view.name)).unwrap_or_default()
}

impl Drawings {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Whether 0.7.0 could lose a plan, a wall it remembers, its sheathing setting or the identity of a point.
    pub fn needs_eighth(&self) -> bool {
        let frame = |recipe: &Value| storey::holds_frame(recipe) || turned::remembers_frame(recipe);
        self.items.len() > MOST_OF_SEVENTH
            || self.sets.iter().flat_map(|set| &set.without).any(frame)
            || self.items.iter().any(|plan| {
                plan.sheathing() == "rows"
                    || plan.recipes().any(|(_, recipe)| frame(recipe))
                    || plan.anchors().any(|anchor| match &**anchor {
                        On::Side { .. } => true,
                        On::Newer(fields) => fields.contains_key("side"),
                        _ => false,
                    })
            })
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// The highest number that was given.
    pub fn last(&self) -> u64 {
        self.last
    }

    /// The next plan gets a higher number than this.
    pub fn count_on_from(&mut self, last: u64) {
        self.last = self.last.max(last);
    }

    /// Whether there are numbers left for so many more, if `last` was given already. A higher number than the last one
    /// could not be read again.
    pub fn have_numbers(&self, more: usize, last: u64) -> bool {
        let numbers = LAST.saturating_sub(self.last.max(last));
        u64::try_from(more).is_ok_and(|more| more <= numbers)
    }

    /// The pictures that lie on the plans.
    pub fn pictures(&self) -> pictures::Kept {
        let things = self.items.iter().flat_map(|own| &own.own);
        let own = things.filter_map(|own| own.kind.picture()?.is.clone());
        own.map(|own| (own.name.clone(), own)).collect()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Arc<Drawing>> {
        self.items.iter()
    }

    pub fn get(&self, id: u64) -> Option<&Arc<Drawing>> {
        self.items.iter().find(|own| own.id == id)
    }

    /// What numbers of walls, openings and the like the plans and the changes on them name.
    pub fn named(&self) -> Named {
        let mut named = Named::default();
        for own in &self.items {
            let further = own.sources.iter().map(|source| &source.recipe);
            for recipe in std::iter::once(&own.recipe).chain(further) {
                if let Some(request) = own.request_of(recipe) {
                    request.say_numbers(&mut named);
                }
                let walls = storey::walls_held(recipe);
                walls.into_iter().for_each(|own| named.unit("wall", own));
            }
            for (key, change) in &own.changes {
                named.thing(key);
                change.also.iter().for_each(|key| named.thing(key));
            }
            for hold in own.own.iter().filter_map(|item| item.hold.as_ref()) {
                hold.say_numbers(&mut named);
            }
            // And what points by hand hang on.
            own.anchors().for_each(|own| own.say_numbers(&mut named));
        }
        for recipe in self.sets.iter().flat_map(|set| &set.without) {
            let walls = storey::walls_held(recipe);
            walls.into_iter().for_each(|own| named.unit("wall", own));
        }
        named
    }

    pub fn sets(&self) -> &[PlanSet] {
        &self.sets
    }

    /// The set that a plan is in.
    pub fn set_of(&self, plan: u64) -> Option<&PlanSet> {
        self.sets.iter().find(|own| own.plans.contains(&plan))
    }

    /// Takes a set in and gives it a number. Its plans leave the sets that they were in.
    pub fn add_set(&mut self, mut set: PlanSet) -> u64 {
        self.last = self.last.saturating_add(1);
        set.id = self.last;
        self.sets.push(set.clone());
        self.put_set(set);
        self.last
    }

    /// Puts a set in the place of the one with its number. An empty one goes.
    pub fn put_set(&mut self, set: PlanSet) {
        for plan in &set.plans {
            self.leave(*plan, Some(set.id));
        }
        if let Some(own) = self.sets.iter_mut().find(|own| own.id == set.id) {
            *own = set;
        }
        self.sets.retain(|own| !own.plans.is_empty());
    }

    /// Takes a plan out of its set, unless that is this one.
    fn leave(&mut self, plan: u64, but: Option<u64>) {
        let items = &self.items;
        let own = items.iter().find(|own| own.id == plan);
        let of = |set: &&mut PlanSet| Some(set.id) != but && set.plans.contains(&plan);
        let set = self.sets.iter_mut().find(of);
        if let (Some(own), Some(set)) = (own, set) {
            set.let_go(own);
        }
        self.sets
            .retain(|own| !own.plans.is_empty() || Some(own.id) == but);
    }

    pub fn remove_set(&mut self, id: u64) {
        self.sets.retain(|own| own.id != id);
    }

    /// Takes a plan in and gives it a number.
    pub fn add(&mut self, mut drawing: Drawing) -> u64 {
        self.last = self.last.saturating_add(1);
        drawing.id = self.last;
        self.items.push(Arc::new(drawing));
        self.last
    }

    /// Puts a plan in the place of the one with its number.
    pub fn put(&mut self, drawing: Arc<Drawing>) {
        let mut items = self.items.iter_mut();
        if let Some(own) = items.find(|own| own.id == drawing.id) {
            *own = drawing;
        }
    }

    /// What was chosen part by part keeps both pieces when one of them is split.
    fn follow_split(
        &mut self,
        pieces: &BTreeMap<ElementId, Vec<ElementId>>,
    ) -> Result<(), CommandError> {
        let pieces = pieces.iter().filter(|(_, parts)| parts.len() > 1);
        let pieces: BTreeMap<_, _> = pieces.map(|(id, parts)| (id.0, parts)).collect();
        if pieces.is_empty() {
            return Ok(());
        }
        for drawing in &mut self.items {
            for index in 0..drawing.views.len() {
                let Some(view) = drawing.views.get(index) else {
                    continue;
                };
                let extras: BTreeSet<_> = view
                    .show
                    .without
                    .iter()
                    .filter_map(|id| pieces.get(id))
                    .flat_map(|parts| parts.iter().map(|part| part.0))
                    .filter(|id| !view.show.without.contains(id))
                    .collect();
                if extras.is_empty() {
                    continue;
                }
                let mut show = view.show.clone();
                show.without.extend(extras);
                if !show.is_sound() {
                    let (plan, key) = (&drawing.name, &view.id);
                    return Err(crate::commands::refused(
                        format!(
                            "Splitting would leave too many parts hidden in view {key} of “{plan}”. Show some parts in that view before splitting."
                        ),
                        format!(
                            "Durch das Teilen wären in Ansicht {key} von „{plan}“ zu viele Teile ausgeblendet. Zeige vor dem Teilen einige Teile in dieser Ansicht wieder an."
                        ),
                    ));
                }
                if let Some(view) = Arc::make_mut(drawing).views.get_mut(index) {
                    view.show = show;
                }
            }
            let added: Vec<_> = drawing
                .recipes()
                .filter_map(|(source, recipe)| {
                    let ids = explicit_ids(recipe)?;
                    let mut known: BTreeSet<_> = ids.iter().filter_map(Value::as_u64).collect();
                    let mut add = Vec::new();
                    for id in ids.iter().filter_map(Value::as_u64) {
                        if let Some(parts) = pieces.get(&id) {
                            add.extend(
                                parts
                                    .iter()
                                    .filter_map(|part| known.insert(part.0).then_some(part.0)),
                            );
                        }
                    }
                    (!add.is_empty()).then_some((source, add))
                })
                .collect();
            for (source, add) in added {
                let recipe = Arc::make_mut(drawing).recipe_mut(source);
                let ids = recipe.and_then(|recipe| recipe.pointer_mut("/scope/of"));
                if let Some(ids) = ids.and_then(Value::as_array_mut) {
                    ids.extend(add.into_iter().map(Value::from));
                }
            }
        }
        Ok(())
    }

    pub(crate) fn follow_merge(&mut self, survivor: ElementId, absorbed: &BTreeSet<u64>) {
        let is_absorbed = |id: u64| id != survivor.0 && absorbed.contains(&id);
        for drawing in &mut self.items {
            let sources: Vec<_> = drawing
                .recipes()
                .filter_map(|(source, recipe)| {
                    let ids = explicit_ids(recipe)?;
                    let ids = || ids.iter().filter_map(Value::as_u64);
                    (ids().any(|id| id == survivor.0) && ids().any(is_absorbed)).then_some(source)
                })
                .collect();
            for source in sources {
                let ids = Arc::make_mut(drawing)
                    .recipe_mut(source)
                    .and_then(|recipe| recipe.pointer_mut("/scope/of"))
                    .and_then(Value::as_array_mut);
                if let Some(ids) = ids {
                    ids.retain(|id| !id.as_u64().is_some_and(is_absorbed));
                }
            }
            let views: Vec<_> = drawing
                .views
                .iter()
                .enumerate()
                .filter_map(|(index, view)| {
                    let without = &view.show.without;
                    (without.contains(&survivor.0) && without.iter().copied().any(is_absorbed))
                        .then_some(index)
                })
                .collect();
            for index in views {
                if let Some(view) = Arc::make_mut(drawing).views.get_mut(index) {
                    view.show.without.retain(|id| !is_absorbed(*id));
                }
            }
        }
    }

    /// Lets all points by hand stay where they are on parts that are mirror images now, and what hangs on them.
    pub fn mirror(&mut self, by: &Mirrored<'_>) {
        for plan in &mut self.items {
            let mut next = Drawing::clone(plan);
            for hold in next.own.iter_mut().filter_map(|own| own.hold.as_mut()) {
                hold.mirror(by);
            }
            let own = next.own.iter_mut().flat_map(|own| own.kind.places_mut());
            let changes = next.changes.values_mut();
            let changes = changes.flat_map(|own| own.add.iter_mut().chain(&mut own.drop));
            own.chain(changes).for_each(|place| place.mirror(by));
            for view in &mut next.views {
                let cuts = view.cut.iter_mut().chain(&mut view.seen_from);
                cuts.for_each(|cut| cut.mirror(by));
                // The picture of a section that was mirrored as well is the same one.
                let is_along = view.cut.as_ref().is_some_and(|cut| cut.is_on(by));
                if let Some(piece) = &mut view.piece {
                    piece.mirror(by, is_along);
                }
            }
            if next != **plan {
                *plan = Arc::new(next);
            }
        }
    }

    pub fn remove(&mut self, id: u64) {
        self.leave(id, None);
        self.items.retain(|own| own.id != id);
    }

    /// Whether a plan shows a storey that has no name, or had none.
    pub fn have_levels(&self) -> bool {
        let mut without = self.sets.iter().flat_map(|set| &set.without);
        self.items.iter().any(|own| storey::is_of_level(own)) || without.any(storey::is_level)
    }

    /// Lets such plans show their storeys, which may be others by their number now.
    pub fn follow(&mut self, storeys: &[Storey]) {
        for own in &mut self.items {
            if let Some(next) = storey::followed(own, storeys) {
                *own = Arc::new(next);
            }
        }
        let without = self.sets.iter_mut().flat_map(|set| &mut set.without);
        for recipe in without.filter(|recipe| storey::is_level(recipe)) {
            storey::follow(recipe, storeys);
        }
    }

    /// All parts of this frame and its recipe went together.
    pub(crate) fn frame_moved(&mut self, construction: u64) {
        self.moved_frames.0.insert(construction);
    }

    /// Lets go of parts that were there `before` and are gone now: what hung on them hangs on what else is there, or
    /// stays where it was.
    pub fn let_go(&mut self, before: &Doc, doc: &Doc) {
        let moved = std::mem::take(&mut self.moved_frames.0);
        turned::recount_frames(&mut self.items, before, doc, &moved);
        let mut storeys = None;
        for own in &mut self.items {
            // The sheet of a part waits for it, or goes on with an equal one.
            if own.part_shown().is_some() {
                continue;
            }
            let mut loose = BTreeMap::<u64, Vec<usize>>::new();
            for (index, view) in own.views.iter().enumerate() {
                let from = view.seen_from.iter().map(|own| &own.at);
                let mut places = view.hangs_on().chain(from);
                if places
                    .any(|place| place.is_gone(&doc.model) && place.now(&before.model).is_some())
                {
                    loose.entry(source_of(&view.id).0).or_default().push(index);
                }
            }
            let mut holds = own.own.iter().filter_map(|own| own.hold.as_ref());
            let changes = own.changes.values();
            let changes = changes.flat_map(|own| own.add.iter().chain(&own.drop));
            let places = own.own.iter().flat_map(|own| own.kind.places());
            let mut places = places.chain(changes);
            let is_beside = |place: &Anchor| place.is_beside_nothing(doc);
            let is_loose =
                !loose.is_empty() || holds.any(|hold| hold.is_gone(doc)) || places.any(is_beside);
            if !is_loose {
                continue;
            }
            let previous = before.drawings.get(own.id);
            let own = Arc::make_mut(own);
            for item in &mut own.own {
                let Some(hold) = &mut item.hold else { continue };
                hold.let_go(before, doc, |host| {
                    let source = source_of(&item.view).0;
                    let recipe = previous.and_then(|plan| plan.recipe_of(source));
                    let Some(request) = recipe.and_then(request_in) else {
                        return true;
                    };
                    let all = storeys.get_or_insert_with(|| storey::storeys_now(before));
                    all.iter().any(|own| own.has(&request.scope, host))
                });
            }
            let changes = own.changes.values_mut();
            let changes = changes.flat_map(|own| own.add.iter_mut().chain(&mut own.drop));
            let places = own.own.iter_mut().flat_map(|own| own.kind.places_mut());
            places
                .chain(changes)
                .for_each(|place| place.let_go(before, doc));
            // Use the current recipe, including any split or merge. An unreadable source
            // cannot vouch for a replacement, even if another view shows one nearby.
            for (source, indices) in loose {
                let parts = own
                    .recipe_of(source)
                    .and_then(request_in)
                    .map(|request| request.parts_to_hold(doc))
                    .unwrap_or_default();
                for index in indices {
                    if let Some(view) = own.views.get_mut(index) {
                        view.let_go(&before.model, doc, &parts);
                    }
                }
            }
        }
    }

    pub fn to_file(&self) -> Value {
        if self.last == 0 && self.rest.is_empty() {
            return Value::Null;
        }
        let items = self.items.iter();
        let items = items.filter_map(|own| serde_json::to_value(own.as_ref()).ok());
        let mut map: serde_json::Map<String, Value> = self.rest.clone().into_iter().collect();
        map.insert("last".to_owned(), Value::from(self.last));
        if let Some(own) = pictures::to_file(&self.pictures()) {
            let all = map.entry("pictures").or_insert_with(|| json!({}));
            give_back(all, &own);
        }
        map.insert("plans".to_owned(), Value::Array(items.collect()));
        if let Some(sets) = serde_json::to_value(&self.sets)
            .ok()
            .filter(|_| !self.sets.is_empty())
        {
            map.insert("sets".to_owned(), sets);
        }
        Value::Object(map)
    }

    /// What can be read, and what to say of the rest.
    pub fn from_file(value: &Value) -> (Self, Option<Message>) {
        let mut drawings = Self::default();
        let Some(map) = value.as_object() else {
            let said = (!value.is_null()).then(|| say_lost(1, 0));
            return (drawings, said);
        };
        let known = |key: &str| matches!(key, "last" | "plans" | "pictures" | "sets");
        let rest = map.iter().filter(|(key, _)| !known(key));
        drawings.rest = rest.map(|(key, own)| (key.clone(), own.clone())).collect();
        let pictures = pictures::from_file(map.get("pictures"));
        let is_unread = is_no(map.get("plans"), Value::is_array);
        let mut plans = usize::from(is_unread);
        let mut pieces = usize::from(is_no(map.get("pictures"), Value::is_object));
        let items = map.get("plans").and_then(Value::as_array);
        let mut work = OutlineWork::default();
        let mut unknown = Vec::new();
        for item in items.into_iter().flatten() {
            let own = Drawing::from_file(item, &mut work);
            let own = own.filter(|_| drawings.items.len() < MOST_DRAWINGS);
            match own.filter(|(own, _)| drawings.get(own.id).is_none()) {
                Some((mut own, lost)) => {
                    if own.check_sheathing() {
                        unknown.push(own.name.clone());
                    }
                    pieces += own.find_pictures(&pictures);
                    drawings.last = drawings.last.max(own.id);
                    drawings.items.push(Arc::new(own));
                    pieces += lost;
                }
                None => plans += 1,
            }
        }
        // What only a newer version knows may show one of the pictures that nothing else does.
        let mut things = drawings.items.iter().flat_map(|own| &own.own);
        if things.any(|own| own.kind == Kind::Newer) {
            let known = drawings.pictures();
            let all = map.get("pictures").and_then(Value::as_object);
            let others = all.into_iter().flatten();
            let others = others.filter(|(name, _)| !known.contains_key(*name));
            let others = others.map(|(name, own)| (name.clone(), own.clone()));
            let others: serde_json::Map<String, Value> = others.collect();
            if !others.is_empty() {
                let others = Value::Object(others);
                drawings.rest.insert("pictures".to_owned(), others);
            }
        }
        pieces += usize::from(is_no(map.get("sets"), Value::is_array));
        let sets = map.get("sets").and_then(Value::as_array);
        for item in sets.into_iter().flatten() {
            let mut own = BTreeSet::new();
            let set = PlanSet::from_file(item, |plan| {
                let is_there = drawings.get(plan).is_some() && drawings.set_of(plan).is_none();
                is_there && own.insert(plan)
            });
            let is_new = |id: u64| {
                drawings.get(id).is_none() && drawings.sets.iter().all(|own| own.id != id)
            };
            match set.filter(|(set, _)| is_new(set.id) && !set.plans.is_empty()) {
                Some((set, lost)) => {
                    drawings.last = drawings.last.max(set.id);
                    drawings.sets.push(set);
                    pieces += lost;
                }
                None => pieces += 1,
            }
        }
        let last = map.get("last").and_then(Value::as_u64);
        let last = last.filter(|last| *last <= LAST);
        drawings.last = drawings.last.max(last.unwrap_or_default());
        let said = (plans + pieces > 0).then(|| say_lost(plans, pieces));
        (drawings, super::fixings::unknown_values(said, &unknown))
    }
}

/// Says how many plans and how many places and changes on the others could not be read.
fn say_lost(plans: usize, pieces: usize) -> Message {
    let whole = (plans > 0).then(|| {
        (
            format!("{plans} {}", plural(plans, "plan", "plans")),
            format!("{plans} {}", plural(plans, "Plan", "Pläne")),
        )
    });
    let changes = (pieces > 0).then(|| {
        (
            format!("{pieces} {} on plans", plural(pieces, "entry", "entries")),
            format!(
                "{pieces} {} auf Plänen",
                plural(pieces, "Eintrag", "Einträge")
            ),
        )
    });
    let (en, de): (Vec<String>, Vec<String>) = whole.into_iter().chain(changes).unzip();
    let count = plans + pieces;
    Message::new(
        format!(
            "{} of this drawing could not be read and {} left out.",
            en.join(" and "),
            plural(count, "is", "are")
        ),
        format!(
            "{} dieser Zeichnung {} nicht lesbar und {}.",
            de.join(" und "),
            plural(count, "war", "waren"),
            plural(count, "fehlt jetzt", "fehlen jetzt")
        ),
    )
}
