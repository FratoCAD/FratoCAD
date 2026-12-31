//! The commands that add views to a plan, show them in another way and take them away.

use std::collections::BTreeSet;
use std::sync::Arc;

use frato_command::{CommandError, Message, Outcome, ViewShows, plural};
use frato_drawing::{Direction, SheetView};
use frato_geom::{DVec2, DVec3};
use frato_timber::ElementId;
use serde_json::json;

use super::commands::{scale_words, wrong_scale};
use super::hold::{Rectangle, flat, hold_cut, hold_piece, hold_section, toward};
use super::of_part::refuse_on_part;
use super::picture::Page;
use super::places::{detail_scale, find_room, smaller_scales};
use super::seen::Seen;
use super::shown::{Cut, Dress, LEAST_PIECE, Layer, Measured, Piece, Show, told};
use super::stored::{Drawing, Placed, SCALES, one_line, prefix, source_of, view_of};
use super::words::{is_beside, next_paper};
use crate::commands::refused;
use crate::doc::Doc;
use crate::params::{Args, bad, need};
use crate::permit::Shared;
use crate::plan_sheets::Request;
use crate::session::Session;
use crate::sheets::paper_key;

/// No piece of a view is larger than this on the paper, in mm.
const MOST_SIZE: f64 = 2000.0;

/// A detail of planned walls at this scale or a larger one shows their timbers and layers.
pub(super) const SHOWS_PARTS: f64 = 20.0;

/// A view that is to come onto a plan.
struct Wanted {
    request: Request,
    /// The scale, if it is not that of the plan.
    scale: Option<f64>,
    piece: Option<Piece>,
    cut: Option<Cut>,
    show: Show,
    /// It shows the timbers of planned walls only because it is that large.
    is_opened: bool,
}

impl Wanted {
    fn new(request: Request) -> Self {
        Self {
            request,
            scale: None,
            piece: None,
            cut: None,
            show: Show::default(),
            is_opened: false,
        }
    }
}

impl Drawing {
    /// How the views of a source are shown, as far as somebody said something about them.
    pub(super) fn dresses(&self, source: u64, doc: &Doc) -> Vec<Dress> {
        let own = self
            .views
            .iter()
            .filter(|view| source_of(&view.id).0 == source);
        let own = own.map(|view| Dress {
            key: source_of(&view.id).1.to_owned(),
            is_away: view.away,
            letter: view.letter.clone(),
            show: view.show.clone(),
            other_layers: view.other_layers(doc),
            clip: view.piece.as_ref().and_then(|piece| piece.now(&doc.model)),
            rings: self.rings_in(view, doc),
        });
        let is_said = |own: &Dress| {
            *own != Dress {
                key: own.key.clone(),
                ..Dress::default()
            }
        };
        own.filter(is_said).collect()
    }

    /// Where a view shows that others are details of it.
    fn rings_in(&self, view: &Placed, doc: &Doc) -> Vec<frato_drawing::Ring> {
        let rings = self.shown_views().filter_map(|own| {
            let piece = own.piece.as_ref()?;
            (piece.of.as_deref() == Some(view.id.as_str())).then_some(())?;
            Some(frato_drawing::Ring {
                key: own.id.clone(),
                letter: own.letter.clone().unwrap_or_default(),
                clip: piece.now(&doc.model)?,
            })
        });
        rings.collect()
    }

    /// The sections keep the letters that they have now, whatever comes and goes.
    fn keep_letters(&mut self, seen: &Seen) {
        for (key, letter) in seen.letters() {
            if let Some(view) = self.view_mut(&key) {
                view.letter.get_or_insert(letter);
            }
        }
    }

    /// A view that was taken away and shows what is wanted now: the same side of the same parts. `layers` is what was
    /// asked for of a wall, if anything was, and `plan` what the whole plan shows.
    fn away_like(
        &self,
        side: &str,
        wanted: &Request,
        (plan, layers): (&Request, Option<&str>),
    ) -> Option<String> {
        let mut away = self
            .views
            .iter()
            .filter(|view| view.away && view.piece.is_none());
        let own = away.find(|view| {
            let has_layers = |asked: &str| {
                let own = view.show.layers.map(Layer::key);
                own.unwrap_or(plan.layers_key()) == asked
            };
            match source_of(&view.id) {
                (1, key) => {
                    key == side && wanted.scope == plan.scope && layers.is_none_or(has_layers)
                }
                // With layers of its own it is no longer what its source says.
                (source, _) => {
                    self.is_like(source, wanted) && (layers.is_none() || view.show.layers.is_none())
                }
            }
        });
        own.map(|view| view.id.clone())
    }
}

/// The keys and names of the views that can be named: those on the sheet, and those that show nothing just now.
fn nameable(page: &Page) -> Vec<(String, String)> {
    let shown = page.sheet.views.iter();
    let shown = shown.map(|view| (view.key.clone(), view.name.clone()));
    let asleep = page.drawing.shown_views();
    let asleep = asleep.filter(|view| shown_view(page, &view.id).is_none());
    let asleep = asleep.map(|view| (view.id.clone(), view.called().to_owned()));
    shown.chain(asleep).collect()
}

fn shown_view<'a>(page: &'a Page, key: &str) -> Option<&'a SheetView> {
    page.sheet.views.iter().find(|view| view.key == key)
}

/// The key of the view with this key or this name. The name without the letter behind it will do if it means only one.
pub(super) fn named_view(page: &Page, name: &str) -> Result<String, CommandError> {
    let wanted = name.trim().to_lowercase();
    let views = nameable(page);
    let listed = |views: &[&(String, String)]| {
        let list = views.iter().map(|(key, name)| format!("{key} ({name})"));
        list.collect::<Vec<_>>().join(", ")
    };
    if let Some((key, _)) = views.iter().find(|(key, _)| key.to_lowercase() == wanted) {
        return Ok(key.clone());
    }
    let begins = |name: &str| {
        let name = name.to_lowercase();
        let rest = name.strip_prefix(&wanted).filter(|_| !wanted.is_empty());
        rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
    };
    let is_whole = |own: &&(String, String)| own.1.to_lowercase() == wanted;
    let mut found: Vec<&(String, String)> = views.iter().filter(is_whole).collect();
    if found.is_empty() {
        found = views.iter().filter(|(_, name)| begins(name)).collect();
    }
    match found.as_slice() {
        [(key, _)] => Ok(key.clone()),
        [] => {
            let list = listed(&views.iter().collect::<Vec<_>>());
            Err(bad(
                "view",
                format!("there is no such view on the plan; there are {list}"),
                format!("Diese Ansicht gibt es auf dem Plan nicht; es gibt {list}"),
            ))
        }
        several => {
            let list = listed(several);
            Err(bad(
                "view",
                format!("several views are called that, so name the key: {list}"),
                format!("So heißen mehrere Ansichten, deshalb den Schlüssel angeben: {list}"),
            ))
        }
    }
}

/// The view as it is on the paper, for what has to be drawn or measured in it.
pub(super) fn need_shown(page: &Page, key: &str) -> Result<SheetView, CommandError> {
    shown_view(page, key).cloned().ok_or_else(|| {
        refused(
            "There is nothing to see in this view just now, so nothing can be chosen in it.",
            "In dieser Ansicht ist gerade nichts zu sehen, deshalb lässt sich darin nichts wählen.",
        )
    })
}

fn newer_view() -> CommandError {
    refused(
        "Only a newer version of FratoCAD can change this view.",
        "Diese Ansicht kann nur eine neuere Version von FratoCAD ändern.",
    )
}

fn view_of_page(page: &Page, args: &Args, name: &'static str) -> Result<String, CommandError> {
    match (args.text(name), nameable(page).as_slice()) {
        (Some(own), _) => named_view(page, own),
        (None, [(only, _)]) => Ok(only.clone()),
        (None, _) => named_view(page, ""),
    }
}

fn scale_of(args: &Args) -> Result<Option<f64>, CommandError> {
    let scale = args.number("scale");
    match scale.filter(|scale| !SCALES.contains(scale)) {
        Some(_) => Err(wrong_scale()),
        None => Ok(scale),
    }
}

/// The scale of the view that a detail is from.
fn scale_of_origin(page: &Page, detail: &Placed) -> Option<f64> {
    let of = detail.piece.as_ref()?.of.as_ref()?;
    shown_view(page, of).map(|view| view.scale)
}

fn layer_of(args: &Args) -> Option<Option<Layer>> {
    Some(match args.choice("layers")? {
        "outside" => Some(Layer::Outside),
        "inside" => Some(Layer::Inside),
        "framing" => Some(Layer::Framing),
        _ => None,
    })
}

/// The rectangle that two points make in a view.
fn rectangle(args: &Args, view: &SheetView) -> Result<Option<Rectangle>, CommandError> {
    let (from, to) = (args.vector("from"), args.vector("to"));
    if from.is_none() && to.is_none() {
        return Ok(None);
    }
    let own = Rectangle::around(view, need(from, "from")?, need(to, "to")?);
    if own.size().min_element() < LEAST_PIECE {
        return Err(bad(
            "to",
            format!(
                "the piece has to be at least {LEAST_PIECE} mm wide and high as this view shows it"
            ),
            format!(
                "Der Ausschnitt muss so, wie diese Ansicht ihn zeigt, mindestens {LEAST_PIECE} mm breit und hoch sein"
            ),
        ));
    }
    // On the paper of the plan that is as far as anything may lie.
    let most = MOST_SIZE * view.scale;
    if own.size().max_element() > most {
        let most = most / 1000.0;
        return Err(bad(
            "to",
            format!("the piece may be {most} m wide and high at most at this scale"),
            format!("Der Ausschnitt darf in diesem Maßstab höchstens {most} m breit und hoch sein"),
        ));
    }
    Ok(Some(own))
}

impl Session {
    /// A piece of a view that hangs on a part in it.
    fn piece_of(
        &self,
        page: &Page,
        view: &SheetView,
        own: &Rectangle,
        (of, round): (Option<String>, bool),
    ) -> Piece {
        let doc = self.history.state();
        let at = hold_piece(&page.seen, view, own, of.is_some(), doc);
        let from = flat(view, at.now(&doc.model).unwrap_or_default());
        let mut piece = Piece {
            at,
            low: (own.low - from).to_array(),
            high: (own.high - from).to_array(),
            round,
            of,
            looks: None,
            rest: std::collections::BTreeMap::new(),
        };
        piece.looked_at_from(toward(view), &doc.model);
        piece
    }

    /// The request for a view of the parts of the plan, or of others that are named.
    fn base_request(&self, page: &Page, args: &Args) -> Request {
        let is_named = args.flag("selected") == Some(true) || args.given("elements");
        let ids = args.elements("elements").filter(|_| is_named);
        let ids: Vec<u64> = ids.unwrap_or_default().iter().map(|id| id.0).collect();
        let mut request = page.request.clone();
        if !ids.is_empty() {
            request = request.of_parts(ids);
        }
        match args.choice("layers") {
            Some(layers) => request.with_layers(layers),
            None => request,
        }
    }

    fn wanted_section(&self, page: &Page, args: &Args) -> Result<Wanted, CommandError> {
        let at = need(args.point_at("at", 0.0), "at")?;
        let asked = args.vector("toward");
        let request = self.base_request(page, args);
        let request = request.cut_open(at, asked, args.number("depth"));
        // Without a direction it is known only now where one looks.
        let (input, _) = self.kept_input(&request, &Shared::new(false))?;
        let plane = input.views.first().and_then(|view| view.cut);
        let normal = plane.map_or(DVec3::X, |cut| cut.plane.normal());
        let doc = self.history.state();
        let place = match args.text("of") {
            Some(name) => {
                let view = need_shown(page, &named_view(page, name)?)?;
                hold_cut(&page.seen, &view, (at, normal), doc)
            }
            None => hold_section(&input, at, normal, &doc.model),
        };
        Ok(Wanted {
            cut: Some(Cut::on(place, normal, &doc.model)),
            ..Wanted::new(request)
        })
    }

    fn wanted_detail(&self, page: &Page, args: &Args) -> Result<Wanted, CommandError> {
        let from = need_shown(page, &view_of_page(page, args, "of")?)?;
        let own = rectangle(args, &from)?;
        let own = own.ok_or_else(|| {
            bad(
                "from",
                "a detail needs two corners, `from` and `to`",
                "Ein Detail braucht zwei Ecken, „from“ und „to“",
            )
        })?;
        let (source, key) = source_of(&from.key);
        let (drawing, model) = (&page.drawing, &self.history.state().model);
        let request = match source {
            1 => Some(page.request.clone()),
            _ => drawing.request_from(source, model),
        };
        let request = request.ok_or_else(newer_view)?;
        // It is shown as the view it comes from, but the dimensions there are those of the whole.
        let show = drawing.view(&from.key).map(|view| view.show.clone());
        let show = Show {
            name: None,
            dimensions: Some(Measured::None),
            ..show.unwrap_or_default()
        };
        let is_round = args.flag("round") == Some(true);
        let mut size = own.size();
        if is_round {
            size = DVec2::splat(size.min_element());
        }
        let scale = detail_scale(size, page.sheet.size, from.scale);
        // Planned walls are one body on the plans of a permit. As large as this one wants to see what they are made of.
        let mut request = request;
        let mut show = show;
        let layers = layer_of(args);
        let is_large = scale_of(args)?.unwrap_or(scale) <= SHOWS_PARTS;
        let is_opened = (is_large || layers.is_some()) && request.show_built(true);
        if is_opened || request.ground.is_some() {
            show.layers = layers.unwrap_or(show.layers);
        }
        if request.ground.is_some()
            && (is_opened || layers.is_some())
            && let Some(ask) = &mut request.permit
        {
            ask.keep_built(layers.is_some());
        }
        Ok(Wanted {
            scale: Some(scale),
            piece: Some(self.piece_of(page, &from, &own, (Some(from.key.clone()), is_round))),
            // The cut goes on hanging where it does.
            cut: drawing.view(&from.key).and_then(|view| view.cut.clone()),
            show,
            is_opened: is_opened && layers.is_none(),
            ..Wanted::new(request.only(key))
        })
    }

    fn wanted_saved(&self, page: &Page, args: &Args) -> Result<Wanted, CommandError> {
        let name = need(args.text("saved"), "saved")?;
        let (scene, shown) = self.saved_view(name)?;
        let shown = shown.iter().map(|id| id.0).collect();
        let request = page.request.as_saved(&scene, shown).ok_or_else(|| {
            refused(
                format!("The saved view {name} does not say from where one looks. Show it, save it again under its name and add it then."),
                format!("Die gemerkte Ansicht {name} sagt nicht, von wo man schaut. Zeige sie, merke sie unter ihrem Namen neu und füge sie dann hinzu."),
            )
        })?;
        Ok(Wanted {
            show: Show {
                name: Some(one_line(name)),
                ..Show::default()
            },
            ..Wanted::new(request)
        })
    }

    pub(super) fn drawing_view_add(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let old = self.drawing_of(args)?;
        refuse_on_part(&old)?;
        let page = self.page_now(&old)?;
        let kind = need(args.choice("view"), "view")?;
        let scale = scale_of(args)?;
        if old.shown_views().count() >= frato_drawing::MAX_VIEWS {
            let most = frato_drawing::MAX_VIEWS;
            return Err(refused(
                format!("A plan has {most} views at most."),
                format!("Ein Plan hat höchstens {most} Ansichten."),
            ));
        }
        let mut next = Drawing::clone(&old);
        next.settle(&page.sheet);
        next.keep_letters(&page.seen);
        let mut wanted = match kind {
            "section" => self.wanted_section(&page, args)?,
            "detail" => self.wanted_detail(&page, args)?,
            "saved" => self.wanted_saved(&page, args)?,
            side => Wanted::new(self.base_request(&page, args).seen_from_side(side)),
        };
        if let Some(name) = args.text("name").map(one_line) {
            wanted.show.name = Some(name).filter(|name| !name.is_empty());
        }
        let is_opened = wanted.is_opened;
        let is_plain = !["section", "detail", "saved"].contains(&kind);
        let asked = (&page.request, args.choice("layers"));
        let back = next.away_like(kind, &wanted.request, asked);
        let mut before = None;
        let key = match back.filter(|_| is_plain) {
            Some(key) => {
                let of_plan = next.scale;
                if let Some(view) = next.view_mut(&key) {
                    view.away = false;
                    let keeps = scale.is_some() || view.keeps_scale();
                    view.scale = scale.or(view.scale).filter(|scale| *scale != of_plan);
                    view.by_hand = keeps && view.scale.is_some();
                    if wanted.show.name.is_some() {
                        view.show.name = wanted.show.name;
                    }
                    before = Some(DVec2::from_array(view.at));
                }
                key
            }
            None => {
                // It goes with what the title block names, and not with a scale that no view has.
                if !next.scale_by_hand {
                    next.on_scale(page.sheet.scale);
                }
                self.put_in(&mut next, wanted, scale)?
            }
        };
        let label = Message::new("Add a view", "Ansicht hinzufügen");
        self.place_new(&page, &mut next, &key, (scale.is_none(), before))?;
        let scale_now = next.view(&key).and_then(|view| view.scale);
        if is_opened && scale_now.is_some_and(|scale| scale > SHOWS_PARTS) {
            // There was only room for a smaller one.
            let source = source_of(&key).0;
            let request = next.request_from(source, &self.history.state().model);
            if let Some(mut request) = request {
                request.show_built(false);
                next.say_anew(source, &request);
            }
        }
        let mut outcome = self.put_drawing_from(label, &page, next)?;
        outcome.value = json!({ "drawing": old.id, "view": key });
        let now = self.history.state().drawings.get(old.id).cloned();
        let shown = now.as_ref().map(|now| self.page_now(now)).transpose()?;
        let beside = shown.as_ref().and_then(|page| {
            let own = shown_view(page, &key).filter(|own| is_beside(&page.sheet, own));
            own.map(|own| own.name.clone())
        });
        if let (Some(now), Some(name), "detail") = (now, beside, kind) {
            let said = self.where_is_room(&page, &now, (&key, &name));
            outcome.notes.extend(said);
        }
        if let Some(page) = shown
            && let Some(view) = shown_view(&page, &key)
            // Of one beside the paper the notice says that.
            && !is_beside(&page.sheet, view)
        {
            let name = &view.name;
            let scale = |language| scale_words(view.scale, language);
            outcome.notes.insert(
                0,
                Message::new(
                    format!(
                        "“{name}” is on the plan, {}.",
                        scale(frato_drawing::Language::English)
                    ),
                    format!(
                        "„{name}“ ist auf dem Plan, {}.",
                        scale(frato_drawing::Language::German)
                    ),
                ),
            );
        }
        Ok(outcome)
    }

    /// Takes a source with its view into a plan. It has no place yet.
    fn put_in(
        &self,
        next: &mut Drawing,
        mut wanted: Wanted,
        scale: Option<f64>,
    ) -> Result<String, CommandError> {
        let (input, _) = match &wanted.request.stands {
            // It lies as the plan does.
            Some(_) => self.kept_input(&wanted.request, &Shared::new(false))?,
            None => self.input_to_keep(&mut wanted.request, &Shared::new(true))?,
        };
        let own = input.keys().into_iter().next();
        let source = own.and_then(|own| Some((next.add_source(&wanted.request)?, own)));
        let Some((source, own)) = source else {
            return Err(refused(
                "This view cannot be added to the plan.",
                "Diese Ansicht lässt sich dem Plan nicht hinzufügen.",
            ));
        };
        let key = format!("{}{own}", prefix(source));
        let is_detail = wanted.piece.is_some();
        let is_cut = input.views.first().is_some_and(|view| view.cut.is_some());
        let letter = if is_detail || is_cut {
            Some(
                next.next_letter(&self.history.state().drawings)
                    .ok_or_else(|| {
                        refused(
                            "No section letter is free.",
                            "Kein Schnittbuchstabe ist mehr frei.",
                        )
                    })?,
            )
        } else {
            None
        };
        let given = scale.filter(|scale| *scale != next.scale);
        let scale = scale.or(wanted.scale);
        next.views.push(Placed {
            id: key.clone(),
            scale: scale.filter(|scale| is_detail || *scale != next.scale),
            // What somebody gave stays when the plan is laid out anew.
            by_hand: given.is_some(),
            letter,
            show: wanted.show,
            piece: wanted.piece,
            cut: wanted.cut,
            ..Placed::default()
        });
        Ok(key)
    }

    /// Looks for room for a view that came just now. Only what is known of the others is on the page.
    fn place_new(
        &mut self,
        page: &Page,
        next: &mut Drawing,
        key: &str,
        (may_shrink, before): (bool, Option<DVec2>),
    ) -> Result<(), CommandError> {
        let seen = self.seen_now(next)?;
        let source = source_of(key).0;
        let view = seen.input_of(source);
        let view = view.and_then(|input| {
            let mut views = input.views.iter();
            views.find(|view| view.id == source_of(key).1)
        });
        let is_isometric = view.is_some_and(|view| view.direction == Direction::Isometric);
        let own = next.view(key).and_then(|view| view.scale);
        let wanted = own.unwrap_or(next.scale);
        let is_detail = next.view(key).is_some_and(Placed::is_detail);
        // A detail stays larger than the view it is from.
        let below = next.view(key).and_then(|view| scale_of_origin(page, view));
        let scales = if (is_isometric || is_detail) && may_shrink {
            let all = smaller_scales(wanted).into_iter();
            all.filter(|scale| *scale == wanted || below.is_none_or(|below| *scale < below))
                .collect()
        } else {
            vec![wanted]
        };
        let mut found = None;
        for scale in scales {
            let room =
                find_room(page, &seen, key, (scale, is_detail), before)?.ok_or_else(|| {
                    refused(
                        "There is nothing to see of the parts in this view.",
                        "In dieser Ansicht ist von den Teilen nichts zu sehen.",
                    )
                })?;
            let is_found = !room.is_beside;
            if is_found || found.is_none() {
                found = Some((scale, room));
            }
            if is_found {
                break;
            }
        }
        let of_plan = next.scale;
        if let (Some((scale, room)), Some(view)) = (found, next.view_mut(key)) {
            view.at = room.at.to_array();
            if scale != wanted {
                view.scale = Some(scale).filter(|scale| *scale != of_plan);
            }
            for (line, leader) in room.follows {
                view.follow(line, Some(leader));
            }
        }
        let name = seen.views().into_iter().find(|(own, _)| own == key);
        if let (Some((_, name)), Some(view)) = (name, next.view_mut(key)) {
            view.name = one_line(&name);
        }
        Ok(())
    }

    /// The scale and the paper that have room for a detail that found none. `page` is the plan without it.
    fn where_is_room(
        &mut self,
        page: &Page,
        now: &Arc<Drawing>,
        (key, name): (&str, &str),
    ) -> Option<Message> {
        let view = now.view(key)?;
        let scale = view.scale.unwrap_or(now.scale);
        let below = scale_of_origin(page, view);
        let seen = self.seen_now(now).ok()?;
        let mut scales = smaller_scales(scale).into_iter().skip(1);
        let scale = scales.find(|scale| {
            let found = find_room(page, &seen, key, (*scale, true), None);
            below.is_none_or(|below| *scale < below)
                && found.is_ok_and(|own| own.is_some_and(|own| !own.is_beside))
        });
        let larger = std::iter::successors(next_paper(now.paper()), |own| next_paper(*own));
        let paper = larger.into_iter().find(|paper| {
            let mut next = Drawing::clone(now);
            let laid = self.stand_anew(&mut next).and_then(|()| {
                self.lay_out(&mut next, (*paper, now.orientation()), None, true)?;
                self.page_now(&Arc::new(next))
            });
            laid.is_ok_and(|page| {
                let own = shown_view(&page, key);
                own.is_some_and(|own| !is_beside(&page.sheet, own))
            })
        });
        let scale = scale.map(|own| {
            (
                format!("at 1:{own} (add it again with scale={own})"),
                format!("in 1:{own} (neu hinzufügen mit „maßstab={own}“)"),
            )
        });
        let paper = paper.map(|own| {
            let (key, own) = (paper_key(own), paper_key(own).to_uppercase());
            (
                format!("on {own} (arrangeplan paper={key})"),
                format!("auf {own} („plananordnen papier={key}“)"),
            )
        });
        let (en, de): (Vec<String>, Vec<String>) = scale.into_iter().chain(paper).unzip();
        Some(if en.is_empty() {
            Message::new(
                format!(
                    "No paper and no smaller scale has room for “{name}” either. Take a smaller piece or a plan of its own."
                ),
                format!(
                    "Auch kein größeres Papier und kein kleinerer Maßstab hat Platz für „{name}“. Nimm einen kleineren Ausschnitt oder einen eigenen Plan."
                ),
            )
        } else {
            Message::new(
                format!("There is room for “{name}” {}.", en.join(" or ")),
                format!("Platz für „{name}“ ist {}.", de.join(" oder ")),
            )
        })
    }

    pub(super) fn drawing_view_edit(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let old = self.drawing_of(args)?;
        refuse_on_part(&old)?;
        let page = self.page_now(&old)?;
        let key = view_of_page(&page, args, "view")?;
        // One that shows nothing just now can be set up as well, and that may bring it back.
        let shown = shown_view(&page, &key).cloned();
        let mut next = Drawing::clone(&old);
        next.settle(&page.sheet);
        let settled = next.clone();
        self.show_layers(&page, &mut next, &key, args)?;
        let piece = self.edited_piece(&page, &key, args)?;
        let without = self.edited_parts(&page, &key, args)?;
        let stands = page.seen.stands();
        let doc = self.history.state();
        let now = shown.as_ref().map(|shown| {
            let now = told(&key, &page.drawing, (&page.seen, &stands), doc);
            (shown.name.clone(), now)
        });
        // What it is told to be and is already changes nothing.
        let is_new = |name: &str, old: fn(&ViewShows) -> bool| {
            let own = args.flag(name);
            own.filter(|own| now.as_ref().is_none_or(|(_, now)| old(now) != *own))
        };
        let Some(view) = next.view_mut(&key) else {
            return Err(newer_view());
        };
        let name = args.text("name").map(one_line);
        let is_called = |name: &String| now.as_ref().is_some_and(|(now, _)| now == name);
        if let Some(name) = name.filter(|name| !is_called(name)) {
            view.show.name = Some(name).filter(|name| !name.is_empty());
        }
        view.show.hidden = is_new("hidden", |now| now.hidden).or(view.show.hidden);
        view.show.numbers = is_new("numbers", |now| now.numbers).or(view.show.numbers);
        view.show.hatching = is_new("hatching", |now| now.hatching).or(view.show.hatching);
        let is_as_now = |own: &str| now.as_ref().is_some_and(|(_, now)| now.dimensions == own);
        if let Some(own) = args.choice("dimensions").filter(|own| !is_as_now(own)) {
            let is_isometric = is_isometric(&page, &key);
            let is_piece = piece.as_ref().unwrap_or(&view.piece).is_some();
            if is_piece && own == "overall" {
                return Err(refused(
                    "A piece of a view has no overall dimensions. Take dimensions=all or dimensions=none.",
                    "Ein Ausschnitt hat keine Gesamtmaße. Nimm „maße=alle“ oder „maße=keine“.",
                ));
            }
            if is_isometric && own != "none" {
                return Err(refused(
                    "An isometric view has no dimensions: lengths cannot be read off it.",
                    "Eine Isometrie hat keine Maße: Längen lassen sich darin nicht ablesen.",
                ));
            }
            view.show.dimensions = Some(match own {
                "overall" => Measured::Overall,
                "none" => Measured::None,
                _ => Measured::All,
            });
        }
        if let Some(piece) = piece {
            view.piece = piece;
        }
        if let Some(without) = without {
            view.show.without = without;
        }
        if let Some(scale) = scale_of(args)? {
            next.scale_view(&page.sheet, &key, scale);
        }
        match args.flag("in_line") {
            Some(false) => next.untie(&key),
            Some(true) if !next.tie(&key, &page.sheet, &stands) => {
                return Err(refused(
                    "No other view of the same scale shows the same places over, under or beside this one.",
                    "Keine andere Ansicht im selben Maßstab zeigt dieselben Stellen über, unter oder neben dieser.",
                ));
            }
            Some(true) => next.make_room_in_line(&key, &page),
            None => {}
        }
        if next == settled {
            return Err(refused(
                "Nothing about this view would change. Say what is to be different, such as scale=10 or dimensions=none.",
                "An dieser Ansicht würde sich nichts ändern. Gib an, wie sie sein soll, etwa „maßstab=10“ oder „maße=keine“.",
            ));
        }
        let seen = self.seen_now(&next)?;
        // A view that showed nothing before may go on doing so.
        if shown.is_some() && !seen.views().iter().any(|(own, _)| *own == key) {
            // What was seen before is wanted again.
            self.page_now(&old).ok();
            return Err(refused(
                "Nothing would be left to see in this view.",
                "In dieser Ansicht wäre nichts mehr zu sehen.",
            ));
        }
        // It stays with its middle where it was.
        let is_cut_anew =
            next.view(&key).map(|view| &view.piece) != old.view(&key).map(|view| &view.piece);
        if let Some(shown) = shown.filter(|_| is_cut_anew && args.number("scale").is_none()) {
            next.keep_picture_in_place(&seen, &shown);
        }
        let label = Message::new("Set up a view", "Ansicht einrichten");
        let mut outcome = self.put_drawing_from(label, &page, next)?;
        outcome.value = json!({ "drawing": old.id, "view": key });
        Ok(outcome)
    }

    /// Which layers of a wall a view shows.
    fn show_layers(
        &self,
        page: &Page,
        next: &mut Drawing,
        key: &str,
        args: &Args,
    ) -> Result<(), CommandError> {
        let (Some(layer), Some(name)) = (layer_of(args), args.choice("layers")) else {
            return Ok(());
        };
        let source = source_of(key).0;
        let model = &self.history.state().model;
        let request = match source {
            1 => Some(page.request.clone()),
            _ => next.request_from(source, model),
        };
        let has_all = request.as_ref().is_some_and(Request::has_all_layers);
        if has_all {
            if let Some(view) = next.view_mut(key) {
                view.show.layers = layer;
            }
            return Ok(());
        }
        // It shows these already.
        if (request.as_ref()).is_some_and(|request| request.layers_key() == name) {
            return Ok(());
        }
        match request.filter(|_| source > 1) {
            Some(request) => next.say_anew(source, &request.with_layers(name)),
            None => {
                return Err(refused(
                    "This plan was made of one kind of layers only. planview view=front layers=outside adds a view with others.",
                    "Dieser Plan ist nur aus einem Teil der Schichten gemacht. „planansicht ansicht=vorn inhalt=außen“ fügt eine Ansicht mit anderen hinzu.",
                ));
            }
        }
        Ok(())
    }

    /// The piece that a view is to show from now on; none if nothing is said about it.
    fn edited_piece(
        &self,
        page: &Page,
        key: &str,
        args: &Args,
    ) -> Result<Option<Option<Piece>>, CommandError> {
        let old = page.drawing.view(key);
        let old = old.and_then(|view| view.piece.as_ref());
        if args.flag("whole") == Some(true) {
            if old.is_some_and(|piece| piece.of.is_some()) {
                return Err(refused(
                    "A detail is a piece of another view and cannot be the whole of it.",
                    "Ein Detail ist ein Ausschnitt einer anderen Ansicht und kann nicht das Ganze zeigen.",
                ));
            }
            return Ok(Some(None));
        }
        if !(args.given("from") || args.given("to")) {
            return Ok(None);
        }
        let shown = &need_shown(page, key)?;
        let Some(own) = rectangle(args, shown)? else {
            return Ok(None);
        };
        if is_isometric(page, &shown.key) {
            return Err(refused(
                "An isometric view is always drawn whole.",
                "Eine Isometrie wird immer ganz gezeichnet.",
            ));
        }
        let doc = self.history.state();
        // It goes on hanging where it does.
        if let Some(piece) = old.filter(|piece| piece.at.part().is_some())
            && let Some(at) = piece.at.now(&doc.model)
        {
            let from = flat(shown, at);
            let mut piece = Piece {
                low: (own.low - from).to_array(),
                high: (own.high - from).to_array(),
                ..piece.clone()
            };
            piece.looked_at_from(toward(shown), &doc.model);
            return Ok(Some(Some(piece)));
        }
        let kind = old.map(|piece| (piece.of.clone(), piece.round));
        let piece = self.piece_of(page, shown, &own, kind.unwrap_or_default());
        Ok(Some(Some(piece)))
    }

    /// The parts that a view is to leave out from now on; none if nothing is said about it.
    fn edited_parts(
        &self,
        page: &Page,
        key: &str,
        args: &Args,
    ) -> Result<Option<BTreeSet<u64>>, CommandError> {
        let Some(how) = args.choice("parts") else {
            if args.given("elements") {
                return Err(bad(
                    "parts",
                    "say what is to happen with these parts: hide, show or only",
                    "Sage dazu, wie es mit diesen Teilen sein soll: hide, show oder only",
                ));
            }
            return Ok(None);
        };
        if how == "all" {
            return Ok(Some(BTreeSet::new()));
        }
        let ids = args.elements("elements").unwrap_or_default();
        let ids: BTreeSet<u64> = ids.iter().map(|ElementId(id)| *id).collect();
        let input = page.seen.input_of(source_of(key).0);
        let parts = input.into_iter().flat_map(|input| &input.parts);
        let parts: BTreeSet<u64> = parts.map(|part| part.id).filter(|id| *id != 0).collect();
        let named: BTreeSet<u64> = ids.intersection(&parts).copied().collect();
        if named.is_empty() {
            return Err(refused(
                "None of the chosen parts is in this view. Select them in the model or on the plan first.",
                "Keines der gewählten Teile ist in dieser Ansicht. Wähle sie erst im Modell oder auf dem Plan.",
            ));
        }
        let old = page.drawing.view(key);
        let old = old
            .map(|view| view.show.without.clone())
            .unwrap_or_default();
        Ok(Some(match how {
            "hide" => old.union(&named).copied().collect(),
            "show" => old.difference(&named).copied().collect(),
            _ => parts.difference(&named).copied().collect(),
        }))
    }

    pub(super) fn drawing_view_delete(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let old = self.drawing_of(args)?;
        refuse_on_part(&old)?;
        let page = self.page_now(&old)?;
        let key = view_of_page(&page, args, "view")?;
        // Views that show nothing just now do not count as other ones.
        let is_seen = shown_view(&page, &key).is_some();
        let has_other = page.sheet.views.iter().any(|view| view.key != key);
        if (is_seen && !has_other) || old.shown_views().count() < 2 {
            return Err(refused(
                "This is the only view with something to see on the plan. dropplan throws the whole plan away.",
                "Das ist die einzige Ansicht des Plans, in der etwas zu sehen ist. „planverwerfen“ verwirft den ganzen Plan.",
            ));
        }
        let mut next = Drawing::clone(&old);
        next.settle(&page.sheet);
        next.keep_letters(&page.seen);
        next.untie(&key);
        let mut name = key.clone();
        if let Some(view) = next.view_mut(&key) {
            view.away = true;
            if let Some(own) = shown_view(&page, &key) {
                view.name = one_line(&own.name);
            }
            if !view.name.is_empty() {
                name.clone_from(&view.name);
            }
        }
        let count = old.changes.keys().filter(|own| view_of(own) == key).count();
        let label = Message::new("Take a view away", "Ansicht wegnehmen");
        let mut outcome = self.put_drawing_from(label, &page, next)?;
        let kept = (count > 0).then(|| {
            (
                format!(
                    " {count} {} by hand in it {} kept in case it comes back.",
                    plural(count, "change", "changes"),
                    plural(count, "is", "are")
                ),
                format!(
                    " {count} {} von Hand darin {} aufgehoben, falls sie zurückkommt.",
                    plural(count, "Änderung", "Änderungen"),
                    plural(count, "bleibt", "bleiben")
                ),
            )
        });
        let (en, de) = kept.unwrap_or_default();
        outcome.notes.insert(
            0,
            Message::new(
                format!("“{name}” is off the plan.{en}"),
                format!("„{name}“ ist vom Plan genommen.{de}"),
            ),
        );
        Ok(outcome)
    }

    pub(super) fn drawing_arrange(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let old = self.drawing_of(args)?;
        if let Some(why) = self.waits_for(&old, &Shared::new(false)) {
            return Err(CommandError::Refused(why));
        }
        let page = self.page_now(&old)?;
        let mut next = Drawing::clone(&old);
        let paper = args.choice("paper").and_then(crate::sheets::paper_named);
        self.stand_anew(&mut next)?;
        let said = self.lay_out(
            &mut next,
            (paper.unwrap_or(old.paper()), old.orientation()),
            None,
            true,
        )?;
        for view in &mut next.views {
            view.by_hand &= view.keeps_scale();
        }
        let label = Message::new("Arrange a plan", "Plan anordnen");
        let mut outcome = self.put_drawing_from(label, &page, next)?;
        let now = self.history.state().drawings.get(old.id).cloned();
        let now = now.unwrap_or(old);
        let scale = self.named_scale(&now);
        let paper = now.paper.to_uppercase();
        let words = |language| scale_words(scale, language);
        outcome.notes.insert(
            0,
            Message::new(
                format!(
                    "The views are laid out anew: {paper}, {}.",
                    words(frato_drawing::Language::English)
                ),
                format!(
                    "Die Ansichten sind neu angeordnet: {paper}, {}.",
                    words(frato_drawing::Language::German)
                ),
            ),
        );
        outcome.notes.extend(said);
        Ok(outcome)
    }
}

fn is_isometric(page: &Page, key: &str) -> bool {
    let (source, own) = source_of(key);
    let input = page.seen.input_of(source);
    let views = input.into_iter().flat_map(|input| {
        let keys = input.keys().into_iter();
        keys.zip(&input.views)
    });
    let mut own = views.filter(|(key, _)| key == own);
    own.any(|(_, view)| view.direction == Direction::Isometric)
}

impl Drawing {
    /// After a view got another piece, what is still seen of it stays at its place on the paper.
    fn keep_picture_in_place(&mut self, seen: &Arc<Seen>, shown: &SheetView) {
        let stands = seen.stands();
        let Some(now) = stands.iter().find(|view| view.key == shown.key) else {
            return;
        };
        let moved = (flat(now, now.origin) - flat(shown, shown.origin)) / shown.scale;
        if let Some(view) = self.view_mut(&shown.key) {
            view.at = (shown.low + moved).to_array();
        }
    }
}
