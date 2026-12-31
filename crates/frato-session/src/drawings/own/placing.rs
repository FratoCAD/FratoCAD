//! The commands that put lines, faces, texts, notes, signs and pictures on a plan, and what `drawing.set` and
//! `drawing.move` do to them.

use std::path::Path;
use std::sync::Arc;

use frato_command::{CommandError, Message, Outcome};
use frato_drawing::{
    Dash, LineKind, LogoError, OwnFill, OwnForm, OwnLetters, OwnPen, OwnTip, Pen, SheetView, Side,
};
use frato_geom::{DVec2, DVec3, GeomError, OutlineWork};

use super::drawn::{
    Area, DIAMETERS, HEIGHTS, MOST_CORNERS, Noted, Pictured, SIZES, SPACINGS, Shape, Sign, SignOf,
    WIDTHS, Written, check_outlines, is_text,
};
use super::{Kind, MOST_PLACES, whole_in};
use crate::commands::refused;
use crate::drawings::anchor::Anchor;
use crate::drawings::commands::unknown_key;
use crate::drawings::own_commands::{full, is_beside, on_paper, own_view, small_way};
use crate::drawings::picture::Page;
use crate::drawings::pictures::{self, MOST_BYTES, Refused};
use crate::drawings::stored::{Drawing, is_near};
use crate::drawings::words::{capital, sign_word};
use crate::params::{Args, bad, need};
use crate::session::Session;
use crate::title_blocks::read_whole;

/// Points closer than this on the paper are one, in mm.
const SAME: f64 = 0.01;
/// A note stands at least so far from what it is about, in mm on the paper.
const NEAREST: f64 = 1.0;
const PEN: Pen = Pen {
    width: 0.25,
    dash: Dash::Full,
};
const HEIGHT: f64 = 2.0;
const GREY: f64 = 0.85;
const SPACING: f64 = 3.0;
const PICTURE: f64 = 60.0;

/// What of `drawing.set` belongs to which kind.
const OF_PENS: [&str; 3] = ["like", "pen", "dash"];
const OF_TEXTS: [&str; 7] = [
    "text", "height", "bold", "upright", "side", "frame", "through",
];
const OF_FACES: [&str; 5] = ["fill", "grey", "spacing", "slope", "border"];
const OF_ALL: [&str; 5] = ["things", "drawing", "point", "to", "value"];

/// What the points of a thing are measured in.
#[derive(Clone)]
pub(in crate::drawings) enum Base {
    View(Box<SheetView>),
    Sheet,
}

impl Base {
    pub(super) fn key(&self) -> &str {
        match self {
            Self::View(view) => &view.key,
            Self::Sheet => "",
        }
    }

    /// Millimetres of its plane in one on the paper.
    pub(super) fn scale(&self) -> f64 {
        match self {
            Self::View(view) => view.scale,
            Self::Sheet => 1.0,
        }
    }

    /// A point of a command in the plane.
    pub(super) fn flat(&self, point: DVec3) -> DVec2 {
        match self {
            Self::View(view) => DVec2::new(point.dot(view.right), point.dot(view.up)),
            Self::Sheet => point.truncate(),
        }
    }

    fn on_paper(&self, point: DVec3) -> DVec2 {
        match self {
            Self::View(view) => on_paper(view, point),
            Self::Sheet => point.truncate(),
        }
    }

    /// A point of its plane on the paper.
    pub(super) fn paper_of(&self, flat: DVec2) -> DVec2 {
        match self {
            Self::View(view) => view.on_paper(flat - self.flat(view.origin)),
            Self::Sheet => flat,
        }
    }

    /// A point of the paper in its plane.
    pub(super) fn flat_of(&self, paper: DVec2) -> DVec2 {
        match self {
            Self::View(view) => self.flat(view.origin) + view.from_paper(paper),
            Self::Sheet => paper,
        }
    }

    /// How far something at `from` goes in the plane when it goes so far on the paper. Over a break it is farther.
    pub(super) fn way(&self, from: DVec2, by: DVec2) -> DVec2 {
        match self {
            Self::View(view) if !view.pieces.is_empty() => {
                self.flat_of(self.paper_of(from) + by) - from
            }
            _ => by * self.scale(),
        }
    }

    pub(super) fn check(&self, name: &str, points: &[DVec3]) -> Result<(), CommandError> {
        let is_there = |at: &DVec3| is_near(&self.on_paper(*at).to_array());
        if points.iter().all(is_there) {
            return Ok(());
        }
        Err(bad(
            name,
            "lies more than 10 m off the sheet",
            "liegt mehr als 10 m neben dem Blatt",
        ))
    }
}

/// In thousandths of a millimetre.
pub(super) fn fine(at: DVec2) -> [f64; 2] {
    ((at * 1000.0).round() / 1000.0).to_array()
}

// ---- values ----

fn dash_of(kind: LineKind) -> Dash {
    match kind {
        LineKind::Hidden | LineKind::Above => Dash::Dashed,
        LineKind::Centre => Dash::DashDotted,
        _ => Dash::Full,
    }
}

/// The pen as the command says, from the one that there is.
fn pen_of(args: &Args, old: OwnPen) -> Result<OwnPen, CommandError> {
    let like = args.choice("like").map(|like| match like {
        "cut" => LineKind::Cut,
        "edge" => LineKind::Edge,
        "hidden" => LineKind::Hidden,
        "centre" => LineKind::Centre,
        "dimension" => LineKind::Dimension,
        _ => LineKind::Visible,
    });
    let own = like.map_or(old, OwnPen::Like);
    if !(args.given("pen") || args.given("dash")) {
        return Ok(own);
    }
    let mut pen = match own {
        OwnPen::Own(pen) => pen,
        OwnPen::Like(kind) => {
            let off = |width: &&f64| (**width - kind.width()).abs();
            let near = WIDTHS.iter().min_by(|a, b| off(a).total_cmp(&off(b)));
            Pen {
                width: near.copied().unwrap_or(PEN.width),
                dash: dash_of(kind),
            }
        }
    };
    if let Some(width) = args.number("pen") {
        let known = WIDTHS.into_iter().find(|own| (own - width).abs() < 1e-6);
        pen.width = known.ok_or_else(|| {
            bad(
                "pen",
                "must be 0.13, 0.18, 0.25, 0.35, 0.5 or 0.7 mm",
                "Die Strichstärke muss 0,13, 0,18, 0,25, 0,35, 0,5 oder 0,7 mm sein",
            )
        })?;
    }
    pen.dash = match args.choice("dash") {
        Some("full") => Dash::Full,
        Some("dashed") => Dash::Dashed,
        Some("dash_dotted") => Dash::DashDotted,
        Some("dotted") => Dash::Dotted,
        _ => pen.dash,
    };
    Ok(OwnPen::Own(pen))
}

fn within(
    name: &str,
    value: f64,
    range: &std::ops::RangeInclusive<f64>,
) -> Result<f64, CommandError> {
    if range.contains(&value) {
        return Ok(value);
    }
    let comma = |value: &f64| value.to_string().replace('.', ",");
    let (low, high) = (range.start(), range.end());
    Err(bad(
        name,
        format!("must be from {low} to {high} mm"),
        format!("muss von {} bis {} mm gehen", comma(low), comma(high)),
    ))
}

fn letters_of(args: &Args, old: OwnLetters) -> Result<OwnLetters, CommandError> {
    let height = args.number("height");
    Ok(OwnLetters {
        height: height.map_or(Ok(old.height), |own| within("height", own, &HEIGHTS))?,
        is_bold: args.flag("bold").unwrap_or(old.is_bold),
        is_upright: args.flag("upright").unwrap_or(old.is_upright),
        side: match args.choice("side") {
            Some("left") => Side::Left,
            Some("middle") => Side::Middle,
            Some("right") => Side::Right,
            _ => old.side,
        },
        is_framed: args.flag("frame").unwrap_or(old.is_framed),
    })
}

const LETTERS: OwnLetters = OwnLetters {
    height: HEIGHT,
    is_bold: false,
    is_upright: false,
    side: Side::Left,
    is_framed: false,
};

/// A text of a command. `\n` in it begins a new line, because a command is typed in one.
fn text_of(text: &str) -> Result<String, CommandError> {
    let text = text.replace("\\n", "\n").replace('\r', "");
    let text = text.trim_end().to_owned();
    if is_text(&text) {
        return Ok(text);
    }
    Err(bad(
        "text",
        "needs something to read, with 60 lines and 4000 letters at most",
        "Der Text darf nicht leer sein und höchstens 60 Zeilen und 4000 Buchstaben haben",
    ))
}

fn tip_of(args: &Args) -> Option<OwnTip> {
    Some(match args.choice("end")? {
        "dot" => OwnTip::Dot,
        "plain" => OwnTip::Plain,
        _ => OwnTip::Arrow,
    })
}

fn arrows_of(args: &Args) -> Option<[bool; 2]> {
    Some(match args.choice("arrows")? {
        "end" => [false, true],
        "start" => [true, false],
        "both" => [true, true],
        _ => [false, false],
    })
}

/// What a face is filled with, from what it is filled with so far.
fn fill_of(args: &Args, old: Option<OwnFill>) -> Result<Option<OwnFill>, CommandError> {
    let is_hatched = ["spacing", "slope"]
        .into_iter()
        .any(|name| args.given(name));
    let fill = match args.choice("fill") {
        Some(fill) => fill,
        None if args.given("grey") => "grey",
        None if is_hatched && !matches!(old, Some(OwnFill::Lines { .. })) => "hatch",
        None => match old {
            None => "none",
            Some(OwnFill::Grey(_)) => "grey",
            Some(OwnFill::Lines { is_crossed, .. }) => {
                if is_crossed {
                    "cross"
                } else {
                    "hatch"
                }
            }
        },
    };
    if fill != "grey" && args.given("grey") {
        return Err(bad(
            "grey",
            "goes only with fill=grey",
            "Der Grauwert gehört nur zu einer grauen Fläche",
        ));
    }
    if !matches!(fill, "hatch" | "cross") && is_hatched {
        return Err(bad(
            "spacing",
            "spacing and slope go only with a hatching",
            "Abstand und Neigung gehören nur zu einer Schraffur",
        ));
    }
    Ok(match fill {
        "none" => None,
        "grey" => {
            let old = match old {
                Some(OwnFill::Grey(grey)) => grey,
                _ => GREY,
            };
            let grey = args.number("grey").map(|dark| {
                let is_known = (0.0..=100.0).contains(&dark);
                is_known.then_some(1.0 - dark / 100.0).ok_or_else(|| {
                    bad(
                        "grey",
                        "must be from 0 for white to 100 for black",
                        "Der Grauwert muss von 0 für Weiß bis 100 für Schwarz gehen",
                    )
                })
            });
            Some(OwnFill::Grey(grey.unwrap_or(Ok(old))?))
        }
        _ => {
            let (angle, spacing) = match old {
                Some(OwnFill::Lines { angle, spacing, .. }) => (angle, spacing),
                _ => (std::f64::consts::FRAC_PI_4, SPACING),
            };
            let given = args.number("spacing");
            Some(OwnFill::Lines {
                angle: args.number("slope").unwrap_or(angle) % std::f64::consts::PI,
                spacing: given.map_or(Ok(spacing), |own| within("spacing", own, &SPACINGS))?,
                is_crossed: fill == "cross",
            })
        }
    })
}

/// Refuses outlines that no face can have.
fn check_face(outlines: &[Vec<[f64; 2]>], scale: f64) -> Result<(), CommandError> {
    let count: usize = outlines.iter().map(Vec::len).sum();
    if count > MOST_CORNERS {
        return Err(bad(
            "points",
            format!("a face has {MOST_CORNERS} corners at most"),
            format!("Eine Fläche hat höchstens {MOST_CORNERS} Ecken"),
        ));
    }
    check_outlines(outlines, scale, &mut OutlineWork::default()).map_err(|error| match error {
        GeomError::SelfIntersecting => bad(
            "points",
            "the outline crosses or touches itself, so it is not clear what lies inside",
            "Der Umriss kreuzt oder berührt sich selbst, damit ist innen nicht von außen zu unterscheiden",
        ),
        GeomError::MisplacedHole => bad(
            "points",
            "a hole must lie inside the face and must not touch its edge or another hole",
            "Eine Aussparung muss ganz in der Fläche liegen und darf weder ihren Rand noch eine andere Aussparung berühren",
        ),
        _ => bad(
            "points",
            "a face needs at least three corners that do not lie on one line",
            "Eine Fläche braucht mindestens drei Ecken, die nicht auf einer Linie liegen",
        ),
    })
}

/// Points without those that lie on the one before.
fn apart(points: &[DVec3], base: &Base, is_round: bool) -> Vec<[f64; 2]> {
    let same = SAME * base.scale();
    let mut out: Vec<DVec2> = Vec::with_capacity(points.len());
    for point in points.iter().map(|at| base.flat(*at)) {
        if out.last().is_none_or(|last| last.distance(point) > same) {
            out.push(point);
        }
    }
    while is_round
        && out.len() > 1
        && out
            .first()
            .zip(out.last())
            .is_some_and(|(a, b)| a.distance(*b) <= same)
    {
        out.pop();
    }
    out.into_iter().map(fine).collect()
}

fn form_of(args: &Args) -> OwnForm {
    match args.choice("form") {
        Some("circle") => OwnForm::Circle,
        Some("arc") => OwnForm::Arc,
        Some("cloud") => OwnForm::Cloud,
        _ => OwnForm::Rectangle,
    }
}

/// Refuses a form whose points do not make it.
fn check_form(form: OwnForm, points: &[[f64; 2]]) -> Result<(), CommandError> {
    let is_there = match (form, points) {
        (OwnForm::Rectangle | OwnForm::Cloud, [a, b]) => a[0] != b[0] && a[1] != b[1],
        _ => Shape::count_of(form).contains(&points.len()),
    };
    if is_there {
        return Ok(());
    }
    let (en, de) = match form {
        OwnForm::Rectangle | OwnForm::Cloud => (
            "two corners across from each other are needed",
            "Nötig sind zwei Ecken, die sich gegenüberliegen",
        ),
        OwnForm::Circle => (
            "the middle and a point on the circle are needed",
            "Nötig sind die Mitte und ein Punkt auf dem Kreis",
        ),
        OwnForm::Arc => (
            "the start, a point on the way and the end are needed",
            "Nötig sind Anfang, ein Punkt dazwischen und das Ende",
        ),
        OwnForm::Line | OwnForm::Closed => (
            "a line needs two points in different places, a closed one three",
            "Eine Linie braucht zwei Punkte an verschiedenen Stellen, eine geschlossene drei",
        ),
    };
    Err(bad("points", en, de))
}

impl Session {
    /// Where the points of a command lie: in the view that it names or in the only one, or on the sheet.
    pub(super) fn base_of(page: &Page, args: &Args) -> Result<Base, CommandError> {
        if args.choice("on") == Some("sheet") {
            if args.given("view") {
                return Err(bad(
                    "view",
                    "goes with a view and not with on=sheet",
                    "Eine Ansicht gehört nicht zu etwas auf dem Blatt",
                ));
            }
            return Ok(Base::Sheet);
        }
        let view = Self::view_of(page, args);
        let view = view.map_err(|error| match error {
            CommandError::BadParameter { name, mut message } if !args.given("view") => {
                message.en += "; on=sheet puts it on the sheet itself";
                message.de += "; „auf=blatt“ setzt es auf das Blatt selbst";
                CommandError::BadParameter { name, message }
            }
            other => other,
        });
        Ok(Base::View(Box::new(view?)))
    }

    fn put_drawn(
        &mut self,
        label: Message,
        old: &Arc<Drawing>,
        base: &Base,
        kind: Kind,
    ) -> Result<Outcome, CommandError> {
        need_room(old, std::iter::once(&kind))?;
        let mut next = self.to_put_on(old);
        let id = next.put_own(base.key(), kind).ok_or_else(full)?;
        self.put_changed(label, old, next, &[id])
    }

    /// What the tip of a note hangs on, as the point of a dimension does. None if there is nothing, or if it points
    /// beside the view.
    pub(super) fn tip_on(
        &self,
        page: &Page,
        base: &Base,
        at: DVec3,
    ) -> Result<Option<Anchor>, CommandError> {
        let Base::View(view) = base else {
            return Ok(None);
        };
        if is_beside(view, at) {
            return Ok(None);
        }
        let on = self.tied_in(page, view, at)?;
        Ok(Some(on).filter(|on| !on.is_free()))
    }

    pub(in crate::drawings) fn drawing_line(
        &mut self,
        args: &Args,
    ) -> Result<Outcome, CommandError> {
        let old = self.drawing_of(args)?;
        let page = self.page_now(&old)?;
        let base = Self::base_of(&page, args)?;
        let points = need(args.points("points"), "points")?;
        base.check("points", points)?;
        let is_closed = args.flag("closed") == Some(true);
        let form = if is_closed {
            OwnForm::Closed
        } else {
            OwnForm::Line
        };
        let points = apart(points, &base, is_closed);
        check_form(form, &points)?;
        let own = Shape {
            form,
            points,
            pen: pen_of(args, OwnPen::Own(PEN))?,
            arrows: arrows_of(args).unwrap_or_default(),
        };
        if is_closed && own.arrows != [false; 2] {
            return Err(no_ends());
        }
        let label = Message::new("Line on the plan", "Linie im Plan");
        self.put_drawn(label, &old, &base, Kind::Shape(own))
    }

    pub(in crate::drawings) fn drawing_shape(
        &mut self,
        args: &Args,
    ) -> Result<Outcome, CommandError> {
        let old = self.drawing_of(args)?;
        let page = self.page_now(&old)?;
        let base = Self::base_of(&page, args)?;
        let form = form_of(args);
        let points = need(args.points("points"), "points")?;
        base.check("points", points)?;
        let points = apart(points, &base, false);
        check_form(form, &points)?;
        let own = Shape {
            form,
            points,
            pen: pen_of(args, OwnPen::Own(PEN))?,
            arrows: arrows_of(args).unwrap_or_default(),
        };
        if form != OwnForm::Arc && own.arrows != [false; 2] {
            return Err(no_ends());
        }
        let label = match form {
            OwnForm::Circle => Message::new("Circle on the plan", "Kreis im Plan"),
            OwnForm::Arc => Message::new("Arc on the plan", "Bogen im Plan"),
            OwnForm::Cloud => Message::new("Cloud on the plan", "Wolke im Plan"),
            _ => Message::new("Rectangle on the plan", "Rechteck im Plan"),
        };
        self.put_drawn(label, &old, &base, Kind::Shape(own))
    }

    pub(in crate::drawings) fn drawing_area(
        &mut self,
        args: &Args,
    ) -> Result<Outcome, CommandError> {
        let old = self.drawing_of(args)?;
        let page = self.page_now(&old)?;
        let points = need(args.points("points"), "points")?;
        if let Some(key) = args.text("into") {
            let of_face = [
                "fill", "grey", "spacing", "slope", "border", "like", "pen", "dash",
            ];
            if let Some(name) = of_face.into_iter().find(|name| args.given(name)) {
                return Err(bad(
                    name,
                    "a hole takes this from its face; `drawing.set` changes the face",
                    "Eine Aussparung hat das von ihrer Fläche; „implanwerte“ ändert die Fläche",
                ));
            }
            return self.cut_out(&old, &page, key.trim(), points);
        }
        let base = Self::base_of(&page, args)?;
        base.check("points", points)?;
        let outlines = vec![apart(points, &base, true)];
        check_face(&outlines, base.scale())?;
        let pen = pen_of(args, OwnPen::Own(PEN))?;
        let start = OwnFill::Lines {
            angle: std::f64::consts::FRAC_PI_4,
            spacing: SPACING,
            is_crossed: false,
        };
        let own = Area {
            outlines,
            fill: fill_of(args, Some(start))?,
            border: (args.flag("border") != Some(false)).then_some(pen),
        };
        if own.fill.is_none() && own.border.is_none() {
            return Err(nothing_seen());
        }
        let label = Message::new("Face on the plan", "Fläche im Plan");
        self.put_drawn(label, &old, &base, Kind::Area(own))
    }

    /// Takes an outline out of a face.
    fn cut_out(
        &mut self,
        old: &Arc<Drawing>,
        page: &Page,
        key: &str,
        points: &[DVec3],
    ) -> Result<Outcome, CommandError> {
        let id = whole_in(key).ok_or_else(|| unknown_key(key))?;
        let base = base_in(page, old, id)?;
        base.check("points", points)?;
        let mut next = Drawing::clone(old);
        let own = next.own_mut(id).ok_or_else(|| unknown_key(key))?;
        let shift = self
            .around(&page.seen)
            .shift(&own.view, own.hold.as_deref());
        let Kind::Area(area) = &mut own.kind else {
            return Err(bad(
                "into",
                "this is no face; plancontents lists them",
                "Das ist keine Fläche; „planinhalt“ zeigt sie",
            ));
        };
        let hole = apart(points, &base, true).into_iter();
        let hole = hole.map(|at| fine(DVec2::from_array(at) - shift));
        area.outlines.push(hole.collect());
        check_face(&area.outlines, base.scale())?;
        let label = Message::new("Hole in a face", "Aussparung in einer Fläche");
        self.put_changed(label, old, next, &[id])
    }

    pub(in crate::drawings) fn drawing_text(
        &mut self,
        args: &Args,
    ) -> Result<Outcome, CommandError> {
        let old = self.drawing_of(args)?;
        let page = self.page_now(&old)?;
        let base = Self::base_of(&page, args)?;
        let at = need(args.vector("at"), "at")?;
        base.check("at", &[at])?;
        let own = Written {
            at: fine(base.flat(at)),
            text: text_of(need(args.text("text"), "text")?)?,
            letters: letters_of(args, LETTERS)?,
        };
        let label = Message::new("Text on the plan", "Text im Plan");
        self.put_drawn(label, &old, &base, Kind::Text(own))
    }

    pub(in crate::drawings) fn drawing_note(
        &mut self,
        args: &Args,
    ) -> Result<Outcome, CommandError> {
        let old = self.drawing_of(args)?;
        let page = self.page_now(&old)?;
        let base = Self::base_of(&page, args)?;
        let at = need(args.vector("at"), "at")?;
        let through = need(args.vector("through"), "through")?;
        base.check("at", &[at])?;
        base.check("through", &[through])?;
        let on = self.tip_on(&page, &base, at)?;
        let own = Noted {
            at: fine(base.flat(at)),
            on,
            by: beside(base.on_paper(through) - base.on_paper(at))?,
            text: text_of(need(args.text("text"), "text")?)?,
            letters: letters_of(args, LETTERS)?,
            end: tip_of(args).unwrap_or_default(),
        };
        let label = Message::new("Note on the plan", "Hinweis im Plan");
        self.put_drawn(label, &old, &base, Kind::Note(own))
    }

    pub(in crate::drawings) fn drawing_sign(
        &mut self,
        args: &Args,
    ) -> Result<Outcome, CommandError> {
        let old = self.drawing_of(args)?;
        let page = self.page_now(&old)?;
        let base = Self::base_of(&page, args)?;
        let at = need(args.vector("at"), "at")?;
        base.check("at", &[at])?;
        let sign = sign_of(args.choice("kind"));
        let mut own = Sign {
            sign,
            at: fine(base.flat(at)),
            size: None,
            diameter: None,
            to: None,
            text: String::new(),
            of: String::new(),
        };
        let is_fastener = sign.fastener().is_some();
        let mut names = args.names().into_iter();
        let is_other = |name: &&str| match *name {
            "size" => is_fastener,
            "diameter" | "to" | "text" => !is_fastener,
            _ => false,
        };
        if let Some(name) = names.find(is_other) {
            return Err(not_of_these(name));
        }
        if is_fastener {
            let diameter = args.number("diameter");
            own.diameter = Some(within(
                "diameter",
                diameter.unwrap_or(usual(sign)),
                &DIAMETERS,
            )?);
            if let Some(to) = args.vector("to") {
                base.check("to", &[to])?;
                // The same place twice: one looks along it.
                let is_apart = base.on_paper(to).distance(base.on_paper(at)) >= NEAREST;
                own.to = is_apart.then(|| fine(base.flat(to)));
            }
            own.text = args.text("text").map_or(Ok(String::new()), beside_sign)?;
        } else {
            let size = args.number("size").unwrap_or(usual(sign));
            own.size = Some(within("size", size, &SIZES)?);
        }
        if sign == SignOf::North {
            own.of = self.north_of(&page, &base)?;
        }
        let word = sign_word(sign);
        let label = Message::new(
            format!("{} on the plan", capital(word.en)),
            format!("{} im Plan", word.de),
        );
        self.put_drawn(label, &old, &base, Kind::Sign(own))
    }

    /// The view that says where north is for an arrow on the sheet, or nothing for one in a view, which says it itself.
    pub(super) fn north_of(&self, page: &Page, base: &Base) -> Result<String, CommandError> {
        let around = self.around(&page.seen);
        if around.north.is_none() {
            return Err(refused(
                "The drawing does not say yet where north is. project north=30 says it, in degrees clockwise from the top of a plan.",
                "Die Zeichnung sagt noch nicht, wo Norden ist. „projekt norden=30“ sagt es, in Grad im Uhrzeigersinn von oben im Plan.",
            ));
        }
        let mut views = page.sheet.views.iter().map(|view| view.key.as_str());
        let found = match base {
            Base::View(view) => Some(view.key.as_str()),
            Base::Sheet => views.find(|key| around.north_in(key).is_some()),
        };
        let found = found.filter(|key| around.north_in(key).is_some());
        let found = found.ok_or_else(|| {
            bad(
                "view",
                "north is seen only from above, in a ground plan or a top view",
                "Norden sieht man nur von oben, im Grundriss oder in der Draufsicht",
            )
        })?;
        Ok(match base {
            Base::View(_) => String::new(),
            Base::Sheet => found.to_owned(),
        })
    }

    pub(in crate::drawings) fn drawing_picture(
        &mut self,
        args: &Args,
    ) -> Result<Outcome, CommandError> {
        let old = self.drawing_of(args)?;
        let page = self.page_now(&old)?;
        let base = Self::base_of(&page, args)?;
        let at = need(args.vector("at"), "at")?;
        base.check("at", &[at])?;
        let width = args.number("width").unwrap_or(PICTURE * base.scale());
        check_width(width, &base)?;
        let path = Path::new(need(args.text("path"), "path")?);
        let most = u64::try_from(MOST_BYTES).unwrap_or(u64::MAX);
        let bytes = read_whole(path, most)?;
        let all = self.history.state().drawings.pictures();
        let picture = pictures::take(&all, bytes).map_err(|why| match why {
            // The words for a logo name other limits and one more kind of file.
            Refused::Bad(LogoError::TooLarge | LogoError::Unknown) => refused(
                "The picture was not taken. It has to be a PNG or JPEG file with 5 MB and 20 million pixels at most.",
                "Das Bild wurde nicht übernommen. Es muss eine PNG- oder JPEG-Datei mit höchstens 5 MB und 20 Millionen Pixeln sein.",
            ),
            Refused::Bad(error) => refused(
                format!("The picture was not taken: {error}."),
                format!("Das Bild wurde nicht übernommen: {}.", error.german()),
            ),
            Refused::Full => refused(
                "There is no room for more pictures in this drawing: 50 MB in all at most.",
                "In dieser Zeichnung ist kein Platz für weitere Bilder: höchstens 50 MB insgesamt.",
            ),
        })?;
        let own = Pictured {
            at: fine(base.flat(at)),
            width,
            picture: picture.name.clone(),
            is: Some(picture),
        };
        let label = Message::new("Picture on the plan", "Bild im Plan");
        self.put_drawn(label, &old, &base, Kind::Picture(own))
    }

    // ---- changing ----

    /// What `drawing.set` does to one of these things.
    pub(in crate::drawings) fn set_drawn(
        &self,
        next: &mut Drawing,
        page: &Page,
        id: u64,
        args: &Args,
    ) -> Result<(), CommandError> {
        let base = base_in(page, next, id)?;
        let Some(own) = next.own_mut(id) else {
            return Ok(());
        };
        own.kind.check_names(args)?;
        let shift = self
            .around(&page.seen)
            .shift(&own.view, own.hold.as_deref());
        // The tip on the paper, from which the text of a note keeps its distance.
        let tip = |own: &Noted| {
            let here = page.seen.scene(base.key(), &self.history.state().model);
            let tied = own.on.as_ref().and_then(|on| on.now(here).ok());
            tied.map_or(DVec2::from_array(own.at) + shift, |at| base.flat(at))
        };
        let from_tip = |own: &Noted, to: DVec3| {
            let to = (base.flat(to) - tip(own)) / base.scale();
            beside(to)
        };
        let moved = match (args.count("point"), args.vector("to")) {
            (Some(which), Some(to)) => Some((which, to)),
            (None, None) => None,
            _ => {
                return Err(bad(
                    "point",
                    "say with point and to which point goes where",
                    "Mit „point“ und „to“ angeben, welcher Punkt wohin kommt",
                ));
            }
        };
        if let Some((which, to)) = moved {
            base.check("to", &[to])?;
            let flat = base.flat(to) - shift;
            match &mut own.kind {
                Kind::Note(own) if which == 1 => {
                    own.on = self.tip_on(page, &base, to)?;
                    own.at = fine(flat);
                }
                Kind::Note(own) if which == 2 => own.by = from_tip(own, to)?,
                Kind::Picture(own) if which == 2 => {
                    let width = (flat.x - own.at[0]).abs();
                    check_width(width, &base)?;
                    own.width = width;
                }
                kind => {
                    let mut points = kind.points_mut().into_iter();
                    let at = which.checked_sub(1);
                    let at = at.and_then(|at| points.nth(at));
                    *at.ok_or_else(|| {
                        bad(
                            "point",
                            "it has no such point",
                            "So viele Punkte hat es nicht",
                        )
                    })? = fine(flat);
                }
            }
        }
        match &mut own.kind {
            Kind::Shape(own) => {
                own.pen = pen_of(args, own.pen)?;
                own.arrows = arrows_of(args).unwrap_or(own.arrows);
                let has_ends = matches!(own.form, OwnForm::Line | OwnForm::Arc);
                if !has_ends && own.arrows != [false; 2] {
                    return Err(no_ends());
                }
                check_form(own.form, &own.points)?;
            }
            Kind::Area(own) => {
                own.fill = fill_of(args, own.fill)?;
                let is_penned = OF_PENS.into_iter().any(|name| args.given(name));
                let has_border = args
                    .flag("border")
                    .unwrap_or(own.border.is_some() || is_penned);
                let pen = pen_of(args, own.border.unwrap_or(OwnPen::Own(PEN)))?;
                own.border = has_border.then_some(pen);
                if own.fill.is_none() && own.border.is_none() {
                    return Err(nothing_seen());
                }
                if moved.is_some() {
                    check_face(&own.outlines, base.scale())?;
                }
            }
            Kind::Text(own) => {
                if let Some(text) = args.text("text") {
                    own.text = text_of(text)?;
                }
                own.letters = letters_of(args, own.letters)?;
            }
            Kind::Note(own) => {
                if let Some(text) = args.text("text") {
                    own.text = text_of(text)?;
                }
                own.letters = letters_of(args, own.letters)?;
                own.end = tip_of(args).unwrap_or(own.end);
                if let Some(to) = args.vector("through") {
                    own.by = from_tip(own, to)?;
                }
            }
            Kind::Sign(own) => {
                if let Some(size) = args.number("size") {
                    own.size = Some(within("size", size, &SIZES)?);
                }
                if let Some(diameter) = args.number("diameter") {
                    own.diameter = Some(within("diameter", diameter, &DIAMETERS)?);
                }
                if let Some(text) = args.text("text") {
                    own.text = beside_sign(text)?;
                }
                if let Some(sign) = args.choice("sign") {
                    own.sign = sign_of(Some(sign));
                }
            }
            Kind::Picture(own) => {
                if let Some(width) = args.number("width") {
                    check_width(width, &base)?;
                    own.width = width;
                }
            }
            _ => {}
        }
        Ok(())
    }
}

impl Kind {
    /// How many points it has.
    pub(in crate::drawings) fn count(&self) -> usize {
        match self {
            Self::Shape(own) => own.points.len(),
            Self::Area(own) => own.outlines.iter().map(Vec::len).sum(),
            Self::Sign(own) => 1 + usize::from(own.to.is_some()),
            _ => 1,
        }
    }

    /// Whether it has a value of this name.
    fn takes(&self, name: &str) -> bool {
        let of = |list: &[&str]| list.contains(&name);
        of(&OF_ALL)
            || match self {
                Self::Shape(_) => of(&OF_PENS) || name == "arrows",
                Self::Area(_) => of(&OF_PENS) || of(&OF_FACES),
                // A note is always level, and its place says on which side the text stands.
                Self::Note(_) => {
                    name == "end" || of(&OF_TEXTS) && !matches!(name, "upright" | "side")
                }
                Self::Text(_) => of(&OF_TEXTS) && name != "through",
                Self::Sign(own) if own.sign.fastener().is_some() => {
                    matches!(name, "diameter" | "text" | "sign")
                }
                Self::Sign(_) => name == "size",
                Self::Picture(_) => name == "width",
                _ => {
                    let is_drawn = of(&OF_PENS) || of(&OF_FACES) || of(&OF_TEXTS);
                    let is_drawn =
                        is_drawn || of(&["arrows", "end", "size", "width", "diameter", "sign"]);
                    name == "through" || !is_drawn
                }
            }
    }

    /// Refuses values that belong to something else.
    pub(in crate::drawings) fn check_names(&self, args: &Args) -> Result<(), CommandError> {
        let mut names = args.names().into_iter();
        let other = names.find(|name| !self.takes(name));
        other.map_or(Ok(()), |name| Err(not_of_these(name)))
    }
}

/// Moves one of these things by so much on the paper. The tip of a note stays on its part.
pub(in crate::drawings) fn move_drawn(next: &mut Drawing, page: &Page, id: u64, by: DVec2) -> bool {
    let Ok(base) = base_in(page, next, id) else {
        return false;
    };
    let Some(own) = next.own_mut(id) else {
        return false;
    };
    if let Kind::Note(own) = &mut own.kind
        && own.on.is_some()
    {
        let to = DVec2::from_array(own.by) + by;
        own.by = small_way(to);
        return to.length() >= NEAREST;
    }
    let points = own.kind.points_mut();
    let first = points.first().map(|at| DVec2::from_array(**at));
    let by = base.way(first.unwrap_or_default(), by);
    for at in points {
        *at = fine(DVec2::from_array(*at) + by);
    }
    own.kind
        .drawn()
        .is_some_and(|kind| kind.is_sound(own.view.is_empty()))
}

/// Refuses more than a plan can hold.
pub(super) fn need_room<'a>(
    old: &'a Drawing,
    more: impl Iterator<Item = &'a Kind> + Clone,
) -> Result<(), CommandError> {
    if !old.takes(more.clone().count()) {
        return Err(full());
    }
    let places = old.own.iter().map(|own| &own.kind).chain(more);
    if places.map(Kind::count).sum::<usize>() > MOST_PLACES {
        return Err(refused(
            "There would be too many points on this plan.",
            "Auf diesem Plan lägen zu viele Punkte.",
        ));
    }
    Ok(())
}

/// Where the points of a thing lie that is on the plan.
pub(super) fn base_in(page: &Page, drawing: &Drawing, id: u64) -> Result<Base, CommandError> {
    let mut own = drawing.own.iter();
    if own.any(|own| own.id == id && own.view.is_empty()) {
        return Ok(Base::Sheet);
    }
    Ok(Base::View(Box::new(own_view(page, drawing, id)?)))
}

/// The way from the tip of a note to its text.
fn beside(by: DVec2) -> Result<[f64; 2], CommandError> {
    if by.length() >= NEAREST {
        return Ok(small_way(by));
    }
    Err(bad(
        "through",
        "the text needs a place beside the point",
        "Der Text braucht einen Platz neben dem Punkt",
    ))
}

fn not_of_these(name: &str) -> CommandError {
    bad(
        name,
        "does not go with what is to be changed here",
        "gehört nicht zu den gewählten Dingen",
    )
}

fn sign_of(kind: Option<&str>) -> SignOf {
    match kind {
        Some("scale") => SignOf::Scale,
        Some("bolt") => SignOf::Bolt,
        Some("screw") => SignOf::Screw,
        Some("dowel") => SignOf::Dowel,
        Some("nail") => SignOf::Nail,
        Some("hole") => SignOf::Hole,
        _ => SignOf::North,
    }
}

/// How large a new sign is: on the paper, or a fastener in the building.
fn usual(sign: SignOf) -> f64 {
    match sign {
        SignOf::North => 15.0,
        SignOf::Scale => 60.0,
        SignOf::Bolt | SignOf::Hole => 16.0,
        SignOf::Screw => 8.0,
        SignOf::Dowel => 12.0,
        SignOf::Nail => 4.0,
    }
}

/// The text beside a fastener. An empty one takes it away.
fn beside_sign(text: &str) -> Result<String, CommandError> {
    if text.trim().is_empty() {
        return Ok(String::new());
    }
    text_of(text)
}

fn check_width(width: f64, base: &Base) -> Result<(), CommandError> {
    let on_paper = width / base.scale();
    if (1.0..=5000.0).contains(&on_paper) {
        return Ok(());
    }
    Err(bad(
        "width",
        "the picture would be narrower than 1 mm or wider than 5 m on the paper",
        "Das Bild wäre auf dem Papier schmaler als 1 mm oder breiter als 5 m",
    ))
}

fn no_ends() -> CommandError {
    bad(
        "arrows",
        "only an open line or an arc has ends for an arrow",
        "Pfeile gehören an die Enden einer offenen Linie oder eines Bogens",
    )
}

fn nothing_seen() -> CommandError {
    bad(
        "border",
        "without a border and without a filling nothing is seen",
        "Ohne Rand und ohne Füllung ist nichts zu sehen",
    )
}
