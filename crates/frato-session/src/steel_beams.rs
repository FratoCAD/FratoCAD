//! Beams of steel: `beam.steel` makes one from the name of its profile, `modify.profile` gives another one.

use std::collections::BTreeSet;

use frato_command::{
    CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind, ParamSpec,
};
use frato_timber::{Element, ElementId, Kind, ModelError, NoProfile, SteelProfile};

use crate::changing::{KEEP, Keep, follow};
use crate::commands::{add_beam, lying, model_error, nothing_selected, refused, take_attributes};
use crate::doc::Doc;
use crate::fit::names;
use crate::modules::Module;
use crate::params::{Args, bad, need, shorten};
use crate::session::Session;
use crate::specs::{COLOUR, ELEMENTS, p, spec, t};

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "beam.steel" => session.create_steel_beam(args),
        "modify.profile" => session.modify_profile(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, id, selection| {
        if id == "beam.steel" {
            return Ok(());
        }
        if selection && session.selection.is_empty() {
            return Err(nothing_selected());
        }
        session.need_elements()
    },
};

const PROFILE: ParamSpec = p(
    "profile",
    "Profile (such as HEB 160, IPE 200, UPE 200, L 80x8, RHS 120x80x5, CHS 114.3x5)",
    "Profil (wie HEB 160, IPE 200, UPE 200, L 80x8, RHS 120x80x5, CHS 114,3x5)",
    ParamKind::Text,
    Fallback::Required,
);

static SPECS: &[CommandSpec] = &[
    spec(
        "beam.steel",
        t("steelbeam", "stahlträger"),
        t("Steel beam", "Stahlträger"),
        t(
            "Makes a steel beam from the name of its profile: IPE, HEA, HEB and UPE by their size, angles (L), hollow sections (RHS, SHS) and pipes (CHS) by their measures. Start and end are the corners of the box around the section at the two ends; the height side faces up, or towards the given direction. A channel opens to the right as seen from the start.",
            "Legt einen Stahlträger nach dem Namen seines Profils an: IPE, HEA, HEB und UPE nach ihrer Größe, Winkel (L), Hohlprofile (RHS, SHS) und Rohre (CHS) nach ihren Maßen. Anfang und Ende sind die Ecken des Kastens um den Querschnitt an beiden Enden; die Höhenseite zeigt nach oben oder in die angegebene Richtung. Ein U-Profil ist vom Anfang aus gesehen nach rechts offen.",
        ),
        CommandGroup::Create,
        None,
        &[
            p(
                "start",
                "Start",
                "Anfang",
                ParamKind::Point,
                Fallback::Required,
            ),
            p("end", "End", "Ende", ParamKind::Point, Fallback::Required),
            PROFILE,
            p(
                "up",
                "Up direction",
                "Richtung nach oben",
                ParamKind::Direction,
                Fallback::Optional,
            ),
            p("name", "Name", "Name", ParamKind::Text, Fallback::Optional),
            p(
                "material",
                "Material",
                "Material",
                ParamKind::Text,
                Fallback::Text("S235"),
            ),
            COLOUR,
        ],
    ),
    spec(
        "modify.profile",
        t("steelprofile", "stahlprofil"),
        t("Change steel profile", "Stahlprofil ändern"),
        t(
            "Gives steel beams another profile. The axis stays where it is, or a side or an edge, as with \"resize\". Joints are worked out anew, and the notes name what no longer fits.",
            "Gibt Stahlträgern ein anderes Profil. Die Achse bleibt, wo sie ist, oder eine Seite oder Kante, wie bei „querschnitt“. Die Verbindungen werden neu berechnet, und die Hinweise nennen, was nicht mehr passt.",
        ),
        CommandGroup::Modify,
        None,
        &[
            ELEMENTS,
            PROFILE,
            p(
                "keep",
                "Stays (axis, side or edge)",
                "Bleibt (Achse, Seite oder Kante)",
                ParamKind::Choice(&KEEP),
                Fallback::Text("axis"),
            ),
        ],
    ),
];

/// The profile that a text names, or why it names none.
fn profile_of(args: &Args) -> Result<SteelProfile, CommandError> {
    let text = need(args.text("profile"), "profile")?;
    let typed = shorten(text.trim());
    SteelProfile::read(text).map_err(|why| match why {
        NoProfile::Unknown => bad(
            "profile",
            format!(
                "{typed:?} is no known profile. There are IPE, HEA, HEB, UPE, L, RHS, SHS and CHS, for example HEB 160 or RHS 120x80x5"
            ),
            format!(
                "„{typed}“ ist kein bekanntes Profil. Es gibt IPE, HEA, HEB, UPE, L, RHS (QRO, RRO), SHS und CHS (RO), zum Beispiel HEB 160 oder RHS 120x80x5"
            ),
        ),
        NoProfile::Size(near) => {
            let near = near.join(", ");
            bad(
                "profile",
                format!("there is no {typed}. The nearest: {near}"),
                format!("{typed} gibt es nicht. Am nächsten: {near}"),
            )
        }
        NoProfile::Numbers => bad(
            "profile",
            format!(
                "{typed:?} has not the right number of measures. Examples: IPE 200, L 100x65x8, RHS 120x80x5, SHS 100x5, CHS 114.3x5"
            ),
            format!(
                "„{typed}“ hat nicht die richtige Zahl von Maßen. Beispiele: IPE 200, L 100x65x8, RHS 120x80x5, SHS 100x5, CHS 114,3x5"
            ),
        ),
        NoProfile::Measures => bad(
            "profile",
            format!("the measures of {typed} make no section: the wall is too thick, or something is too small or too large"),
            format!("Aus den Maßen von {typed} wird kein Querschnitt: Die Wand ist zu dick, oder etwas ist zu klein oder zu groß"),
        ),
    })
}

/// Gives the steel beams among the elements another profile and lets everything follow that depends on it.
fn change_profile(
    doc: &mut Doc,
    ids: &[ElementId],
    profile: SteelProfile,
    keep: Keep,
    outcome: &mut Outcome,
) -> Result<(), CommandError> {
    let before = doc.model.clone();
    let mut others = Vec::new();
    let mut is_changed = false;
    for id in ids {
        let element = before.element(*id);
        let element = element.ok_or_else(|| model_error(ModelError::UnknownElement(*id)))?;
        let Some(own) = element.profile() else {
            others.push(*id);
            continue;
        };
        // One that was mirrored stays so.
        let next = profile.like(own);
        if next == own {
            continue;
        }
        let body = next.body(element.length()).map_err(model_error)?;
        let next = element.resized(Kind::Body(body), keep.shares(element));
        doc.model
            .replace_element(*id, next.map_err(model_error)?)
            .map_err(model_error)?;
        is_changed = true;
    }
    if !others.is_empty() {
        let names = names(&before, &others);
        let (en, de) = (
            format!("Only steel beams have a profile. These are none: {names}."),
            format!("Ein Profil haben nur Stahlträger. Diese sind keine: {names}."),
        );
        if others.len() == ids.len() {
            return Err(refused(en, de));
        }
        outcome.notes.push(Message::new(en, de));
    }
    if !is_changed {
        outcome.notes.push(Message::new(
            "Nothing changed: this is their profile already.",
            "Nichts geändert: Das ist schon ihr Profil.",
        ));
        return Ok(());
    }
    follow(doc, &before, outcome)
}

impl Session {
    fn create_steel_beam(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let (frame, length) = lying(args)?;
        let body = profile_of(args)?.body(length).map_err(model_error)?;
        let mut element = Element::body(frame, body).map_err(model_error)?;
        take_attributes(&mut element, args, None)?;
        self.edit(
            Message::new("Create steel beam", "Stahlträger anlegen"),
            None,
            move |doc, outcome| add_beam(doc, element, outcome),
        )
    }

    fn modify_profile(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let ids = need(args.elements("elements"), "elements")?.to_vec();
        let profile = profile_of(args)?;
        let keep = Keep::Named(need(args.choice("keep"), "keep")?);
        // Typing in one field is one step.
        let sorted: BTreeSet<u64> = ids.iter().map(|id| id.0).collect();
        self.edit(
            Message::new("Change steel profile", "Stahlprofil ändern"),
            Some(format!("profile:{sorted:?}:{keep:?}")),
            move |doc, outcome| change_profile(doc, &ids, profile, keep, outcome),
        )
    }
}
