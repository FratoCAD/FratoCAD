//! English and German texts for everything the model can refuse or warn about.

use frato_command::{Language, Message, number, plural};

use crate::error::ModelError;
use crate::joint::Face;
use crate::part::{IssueKind, apart, at_least, at_most};

impl From<&IssueKind> for Message {
    fn from(issue: &IssueKind) -> Self {
        let en = issue.to_string();
        let de = match issue {
            IssueKind::MissingElement(id) => format!("Das Element {id} gibt es nicht mehr."),
            IssueKind::NotABeam(id) => format!("Das Element {id} ist kein Balken."),
            IssueKind::UnsupportedSection => {
                "Diese Verbindung braucht einen rechteckigen Querschnitt.".to_owned()
            }
            IssueKind::DoNotMeet => "Die Hölzer treffen sich nicht (mehr).".to_owned(),
            IssueKind::EndsBefore { gap, .. } => {
                format!("Der Balken endet {gap:.0} vor dem Holz.")
            }
            IssueKind::GoesPast { by, .. } => format!(
                "Der Balken läuft {by:.0} über das Holz hinaus. Diese Verbindung braucht ein Ende, das höchstens 1000 davon weg ist."
            ),
            IssueKind::OutOfEnd(host) => format!(
                "Der Teil, der stehen bleiben soll, beginnt am Ende des Holzes {host} und nicht an einer Seite davon. Dort lässt er sich nicht schneiden, an diesem Holz kann nur der andere Teil enden."
            ),
            IssueKind::SawnOff { guest, host } => format!(
                "Das Holz {guest} ist vor seinem Sitz am Holz {host} abgeschnitten. Die Bearbeitung für dieses Paar entfällt."
            ),
            IssueKind::ShortTenon => "Ein anderer Schnitt nimmt einen Teil des Zapfens weg. Das Loch bleibt in voller Tiefe.".to_owned(),
            IssueKind::OnlyTouch => {
                "Die Hölzer berühren sich nur, die Verbindung würde kein Holz wegnehmen.".to_owned()
            }
            IssueKind::Beside { guest, host, of, .. } => {
                format!("Von {of:.0} mm des Holzes {guest} liegt nichts auf dem Holz {host}.")
            }
            IssueKind::ParallelAxes => "Die Balken laufen parallel.".to_owned(),
            IssueKind::AngleTooSteep => {
                "Der Schnitt liegt zu flach zur Balkenachse.".to_owned()
            }
            IssueKind::DovetailTooWide { width, length } => {
                format!(
                    "Für diese Schräge ist der Schwalbenschwanz zu breit. Mit breite={} und länge={} passt er.",
                    number(*width, 0, Language::German),
                    number(*length, 0, Language::German)
                )
            }
            IssueKind::EntryClosed => {
                "Von dieser Seite lässt sich das Holz nicht einlegen, nur von den beiden neben der Anschlussfläche."
                    .to_owned()
            }
            IssueKind::FarFromEnd => {
                "Das Balkenende ist mehr als 1000 mm von der Schnittfläche entfernt.".to_owned()
            }
            IssueKind::CutsAwayPart => {
                "Der Schnitt würde das ganze Holz wegnehmen.".to_owned()
            }
            IssueKind::TenonOutsideSection => {
                "Der Zapfen passt nicht in den Querschnitt.".to_owned()
            }
            IssueKind::TenonNarrower { width, wanted } => {
                format!(
                    "Zapfen {} statt {} breit, mehr gibt das Holz nicht her.",
                    apart(*width, *wanted).replace('.', ","),
                    apart(*wanted, *width).replace('.', ",")
                )
            }
            IssueKind::TenonTooDeep { most } if *most < 1.0 => {
                "Der Zapfen ist zu schmal für diese Schräge, an seinem Ende müssen 10 mm stehen bleiben."
                    .to_owned()
            }
            IssueKind::TenonTooDeep { most } => format!(
                "Der Zapfen ist für diese Schräge zu tief, er liefe unten spitz zu. Bis {most:.0} mm geht es."
            ),
            IssueKind::NoOverlap => "Die Balken überdecken sich in der Höhe nicht.".to_owned(),
            IssueKind::NoContact => "Die Kerve berührt das Holz nicht.".to_owned(),
            IssueKind::BoreMisses(id) => format!("Die Bohrung trifft {id} nicht."),
            IssueKind::DepthLimitExceeded { depth, limit } => {
                format!(
                    "Die Kerve ist {} mm tief, erlaubt sind {} mm.",
                    number(*depth, 1, Language::German),
                    number(*limit, 1, Language::German)
                )
            }
            IssueKind::Degenerate => "Die Maße ergeben keine brauchbare Form.".to_owned(),
            IssueKind::PlaneMissesPart => {
                "Die Schnittebene berührt das Holz nicht.".to_owned()
            }
            IssueKind::RecessMissesPart => "Die Aussparung berührt das Holz nicht.".to_owned(),
            IssueKind::RecessCutsThrough => {
                "Die Aussparung würde das Holz in zwei Teile trennen; dafür gibt es „durchschneiden“."
                    .to_owned()
            }
            IssueKind::NoPitch => {
                "Der Sparren ist waagerecht oder senkrecht; Auflager und Fersenseite lassen sich nicht bestimmen."
                    .to_owned()
            }
            IssueKind::Askew => {
                "Die Hölzer stehen schief zueinander; diese Verbindung braucht parallele Seitenflächen."
                    .to_owned()
            }
            IssueKind::StepAngle { degrees } => {
                format!(
                    "Das Holz trifft unter {} Grad auf; ein Versatz braucht 10 bis 80 Grad.",
                    number(*degrees, 1, Language::German)
                )
            }
            IssueKind::TooDeep { depth, limit } => {
                format!(
                    "{} mm sind hier zu tief; es müssen weniger als {} mm sein.",
                    number(*depth, 1, Language::German),
                    number(*limit, 1, Language::German)
                )
            }
            IssueKind::NoBearingWood => {
                "Es bleibt kein Holz stehen, gegen das sich die Verbindung stützen kann.".to_owned()
            }
            IssueKind::NotInLine => {
                "Die Balken liegen nicht Ende an Ende in einer Linie mit gleichem Querschnitt."
                    .to_owned()
            }
            IssueKind::FastenerHitsNothing => {
                "Das Verbindungsmittel geht durch kein Holz.".to_owned()
            }
            IssueKind::Waits { off, of } => format!(
                "Die ganze Bearbeitung wartet und fehlt bei den Beschlägen und in den Listen, bis ein Holz sie ganz fasst (Schrauben oder Bohrungen: {of}, außerhalb von diesem Holz: Nr. {off})."
            ),
            IssueKind::FastenerMisses(id) => {
                format!("Das Verbindungsmittel geht nicht mehr durch das Holz {id}.")
            }
            IssueKind::FastenersShort { missing, of } => {
                format!(
                    "{missing} von {of} Verbindungsmitteln {} nicht durch die Hölzer, für die sie gedacht {}.",
                    plural(*missing, "geht", "gehen"),
                    plural(*missing, "ist", "sind")
                )
            }
            IssueKind::FastenerTooShort { length, needed } => {
                format!("Das Verbindungsmittel ist {length:.0} mm lang, nötig sind {needed:.0} mm.")
            }
            IssueKind::ThreadTooShort {
                sits,
                needed,
                holds,
                ..
            } => {
                let what = holds.map_or_else(
                    || "Für jede übliche Schraube ist das Holz zu dünn.".to_owned(),
                    |screw| {
                        let of = |value| number(value, 1, Language::German).replace(",0", "");
                        let (diameter, length) = (of(screw.diameter), of(screw.length));
                        format!("Halten würde eine mit {diameter} mm Durchmesser und {length} mm Länge.")
                    },
                );
                format!(
                    "Vom Gewinde sitzen nur {:.0} mm im letzten Holz, nötig sind {:.0} mm. {what}",
                    at_most(*sits),
                    at_least(*needed)
                )
            }
            IssueKind::FastenerSticksOut { by } => {
                format!("Das Verbindungsmittel steht am Ende {by:.0} mm heraus.")
            }
            IssueKind::FastenerNotFlat { needed } => {
                format!("Kopf oder Mutter liegen nicht flach auf dem Holz; eine {needed:.0} mm tiefe Senkung schafft einen Sitz.")
            }
            IssueKind::SinkTooNarrow { needed } => {
                format!(
                    "Die Senkung ist für die Ecken von Kopf oder Mutter zu eng. Nimm mindestens {:.0} mm Durchmesser.",
                    at_least(*needed)
                )
            }
            IssueKind::SlotSaws(id) => {
                format!("Das Langloch reicht in {id} von Seite zu Seite und sägt das Holz durch. Mach es kürzer.")
            }
            IssueKind::SlotOpen(id) => {
                format!("Ein Langloch läuft in {id} über die Kante hinaus und ist dort offen.")
            }
            IssueKind::SlotsMeet => {
                "Die Langlöcher gehen ineinander über, weil sie länger sind als der Abstand der Verbindungsmittel."
                    .to_owned()
            }
            IssueKind::CannotGrow { id, by } => {
                format!("Das Element {id} ist ein fertiger Körper; eine Verbindung kann es nicht um {by:.1} mm verlängern.")
            }
            IssueKind::NoSolid(id) => {
                format!("Das Element {id} ist eine offene Fläche ohne Inneres; davon lässt sich nichts wegschneiden.")
            }
            IssueKind::NoClearance(id) => {
                format!("Der Form von Element {id} kann ein Schnitt nur ohne Spiel folgen.")
            }
            IssueKind::PlateTooSmall { width, depth } => {
                format!(
                    "Das Stahlblech ist zu klein: Mit zwei Durchmessern von jedem Verbindungsmittel bis zum Rand muss es {:.0} mm breit und {:.0} mm tief sein.",
                    at_least(*width),
                    at_least(*depth)
                )
            }
            IssueKind::PlateLeavesSlot { id, missing, of } => {
                let go = if *missing == 1 { "geht" } else { "gehen" };
                format!(
                    "Das Stahlblech füllt den Schlitz in {id} nicht: {missing} von {of} Verbindungsmitteln dort {go} am Stahl vorbei."
                )
            }
            IssueKind::FastenersPassPlate { id, missing, of } => {
                let go = if *missing == 1 { "geht" } else { "gehen" };
                format!(
                    "Das Stahlblech reicht in {id} nicht zu jedem Verbindungsmittel: {missing} von {of} dort {go} daran vorbei."
                )
            }
            IssueKind::HangerGap { by } => {
                format!("Das Holz endet {by:.0} mm vor der Fläche, an der sein Balkenschuh sitzt.")
            }
            IssueKind::HangerSlopes => {
                "Das Holz trifft geneigt auf die Fläche; für einen Balkenschuh muss es in der Höhe rechtwinklig dazu liegen."
                    .to_owned()
            }
            IssueKind::HangerWidth { width, timber } => {
                format!(
                    "Der Balkenschuh ist innen {} mm breit, das Holz {} mm.",
                    apart(*width, *timber).replace('.', ","),
                    apart(*timber, *width).replace('.', ",")
                )
            }
            IssueKind::HangerAskew => {
                "Das Holz steht um mehr als 45 Grad schräg zur Fläche; so weit geht ein Balkenschuh nicht."
                    .to_owned()
            }
            IssueKind::HangerShallow { depth, least } => {
                format!(
                    "Der Boden des Balkenschuhs ist {depth:.0} mm tief; bei dieser Schräge braucht er mehr als {least:.0} mm."
                )
            }
            IssueKind::HangerTurned => {
                "Der Boden des Balkenschuhs zeigt nicht nach unten, so trägt er das Holz nicht."
                    .to_owned()
            }
            IssueKind::HangerTooHigh { height, timber } => {
                format!("Der Balkenschuh ist {height:.0} mm hoch, das Holz nur {timber:.0} mm.")
            }
            IssueKind::SizeOutside { name, value, low, high } => {
                format!(
                    "{} ist {}, erlaubt sind {} bis {}.",
                    name_de(name),
                    plain(*value),
                    plain(*low),
                    plain(*high)
                )
            }
            IssueKind::BracketGone { id, side } => {
                let side = match side {
                    Face::XMin => "Am Anfang",
                    Face::XMax => "Am Ende",
                    Face::YMin => "An der Vorderseite",
                    Face::YMax => "An der Rückseite",
                    Face::ZMin => "An der Unterseite",
                    Face::ZMax => "An der Oberseite",
                };
                format!(
                    "{side} von {id} sitzt kein Winkel, dort treffen sich die beiden nicht."
                )
            }
            IssueKind::FacesNotSquare => {
                "Die beiden Flächen stehen nicht im rechten Winkel zueinander.".to_owned()
            }
            IssueKind::SteelStandsOut { id, percent } => {
                format!("Nur {percent:.0} % einer Seite des Blechs liegen an {id} an.")
            }
            IssueKind::PlateMisses => {
                "Das Stahlblech erreicht von keinem Ende und keiner Seite des Balkens aus alle Verbindungsmittel."
                    .to_owned()
            }
        };
        Message::new(en, de)
    }
}

impl From<&ModelError> for Message {
    fn from(error: &ModelError) -> Self {
        let en = error.to_string();
        let de = match error {
            ModelError::UnknownElement(id) => format!("Das Element {id} gibt es nicht."),
            ModelError::UnknownJoint(id) => format!("Die Verbindung {id} gibt es nicht."),
            ModelError::Geometry(geometry) => geometry.german().to_owned(),
            ModelError::OutOfRange(name) => {
                format!("{} liegt außerhalb des erlaubten Bereichs.", name_de(name))
            }
            ModelError::Limits {
                name,
                value,
                low,
                high,
                low_open,
            } => limits_de(name, *value, *low, *high, *low_open),
            ModelError::NothingLeft { id, length, by } => {
                let [length, by] = [length, by].map(|mm| number(*mm, 1, Language::German));
                format!(
                    "Von {id} bliebe nichts übrig: Es ist {length} lang und müsste um {by} kürzer werden. Weniger weit gehen oder es mitwählen."
                )
            }
            ModelError::Invalid(text) => invalid_de(text).to_owned(),
            ModelError::TooManyNew { made, most } => format!(
                "Das ergäbe {made} neue Teile und Verbindungen; ein Befehl legt höchstens {most} an."
            ),
            ModelError::IdsExhausted => "Es sind keine neuen Nummern mehr frei.".to_owned(),
            ModelError::Inconsistent(_) => {
                "Die Datei ist in sich widersprüchlich und wurde nicht geladen.".to_owned()
            }
            ModelError::Unfit(issue) => Self::from(issue).de,
        };
        Message::new(en, de)
    }
}

/// What was given, and what is allowed, in the unit the thing is measured in.
fn limits_de(name: &str, value: f64, low: f64, high: f64, low_open: bool) -> String {
    let what = name_de(name);
    if !value.is_finite() {
        return format!("{what} ist keine Zahl.");
    }
    let unit = match name {
        "count" | "ratio" => "",
        "mitre" | "plumb" | "flank" | "chamfer angle" => " Grad",
        _ => " mm",
    };
    let degrees = unit == " Grad";
    let turn = |x: f64| if degrees { x.to_degrees() } else { x };
    let (value, low, high) = (plain(turn(value)), plain(turn(low)), plain(turn(high)));
    let allowed = if low_open && low == "0" {
        format!("mehr als 0 bis {high}{unit}")
    } else {
        format!("von {low} bis {high}{unit}")
    };
    format!("{what} ist {value}{unit}; erlaubt ist {allowed}.")
}

/// A number without needless decimals, with a decimal comma.
fn plain(value: f64) -> String {
    if value.fract() == 0.0 {
        number(value, 0, Language::German)
    } else {
        let text = number(value, 2, Language::German);
        text.trim_end_matches('0').trim_end_matches(',').to_owned()
    }
}

fn name_de(name: &str) -> &str {
    match name {
        "position" => "Die Lage",
        "section width" => "Die Querschnittsbreite",
        "section height" => "Die Querschnittshöhe",
        "section diameter" => "Der Durchmesser",
        "diameter" => "Der Durchmesser",
        "length" => "Die Länge",
        "thickness" => "Die Dicke",
        "outline" => "Der Umriss",
        "inset" => "Der Rücksprung",
        "mitre" => "Der Gehrungswinkel",
        "plumb" => "Der Lotwinkel",
        "tenon thickness" => "Die Zapfendicke",
        "tenon width" => "Die Zapfenbreite",
        "tenon length" => "Die Zapfenlänge",
        "tenon height" => "Die Zapfenhöhe",
        "flank" => "Der Flankenwinkel",
        "tenon offset" => "Der Zapfenversatz",
        "play" => "Das Spiel",
        "ratio" => "Das Teilungsverhältnis",
        "depth limit" => "Die Tiefenbegrenzung",
        "depth" => "Die Tiefe",
        "drilling origin" => "Der Bohrungsanfang",
        "drilling direction" => "Die Bohrrichtung",
        "count" => "Die Anzahl",
        "cut plane" => "Die Schnittebene",
        "cut plane direction" => "Die Richtung der Schnittebene",
        "clearance" => "Das Spiel",
        "distance" => "Der Abstand",
        "breadth" => "Die Breite",

        "profile size" => "Die Breite des Profils",
        "profile depth" => "Die Tiefe des Profils",
        "profile stops" => "Was an beiden Enden stehen bleibt,",
        "chamfer size" => "Die Größe der Fase",
        "chamfer depth" => "Die Fase auf der Seite des Holzes",
        "chamfer angle" => "Der Winkel der Fase",
        "head length" => "Die Länge des Kopfs",
        "head depth" => "Die Höhe des Kopfs",
        "corner" => "Die Lage der inneren Ecke",
        "countersink" => "Die Senkung",
        "plate" => "Das Stahlblech",
        "slot" => "Das Langloch",
        "direction" => "Die Richtung",
        "spacing" => "Der Abstand",
        "source" => "Der Name der Herkunft",
        "body" => "Der Körper",
        "height" => "Die Höhe",
        "flange" => "Der Flansch",
        "sheet" => "Die Blechdicke",
        "leg" => "Der Schenkel",
        other => other,
    }
}

fn invalid_de(text: &str) -> &str {
    match text {
        "a joint needs the old axes" => "Eine Verbindung braucht die bisherigen Achsen.",
        "a joint needs two different elements" => {
            "Eine Verbindung braucht zwei verschiedene Hölzer."
        }
        "seat and heel need different axes" => {
            "Auflager und Ferse müssen an verschiedenen Flächenrichtungen liegen."
        }
        "a drilling needs an element" => "Eine Bohrung braucht mindestens ein Holz.",
        "an element is named twice" => "Ein Holz ist doppelt genannt.",
        "this joint cannot have these pieces" => {
            "Die Verbindung kann diese Stücke nicht mitnehmen."
        }
        "a tenon is either square or flat" => {
            "Ein Zapfen ist entweder rechtwinklig oder abgestirnt."
        }
        "a dovetail opens to a face beside the one it sits in" => {
            "Ein Schwalbenschwanz öffnet sich zu einer Fläche neben der, in der er sitzt."
        }
        "a hanger carries a side of the timber" => {
            "Ein Balkenschuh trägt eine Längsseite des Holzes."
        }
        "a splice opens to a side face" => "Ein Längsstoß öffnet sich zu einer Seitenfläche.",
        "a body needs faces or edges" => "Ein Körper braucht Flächen oder Kanten.",
        "a fastener needs a direction" => {
            "Ein Verbindungsmittel braucht eine Richtung; sie fehlt oder ist null."
        }
        "nothing is selected" => "Es ist nichts ausgewählt.",
        "the kept side must not lie in the plane" => {
            "Die Seite, die bleibt, darf nicht in der Schnittebene liegen."
        }
        "a fastener needs an element" => "Ein Verbindungsmittel braucht mindestens ein Holz.",
        "a countersink must be wide enough for the washer, the head or the nut" => {
            "Eine Senkung muss für Scheibe, Kopf oder Mutter breit genug sein."
        }
        "a slotted hole needs a hole" => {
            "Ein Langloch braucht eine Bohrung; hier ist keine vorgesehen."
        }
        "a slotted hole must be longer than the hole is wide" => {
            "Ein Langloch muss länger sein, als die Bohrung breit ist."
        }
        "where the thread of a screw holds there is no slotted hole" => {
            "Wo das Gewinde einer Schraube hält, gibt es kein Langloch."
        }
        "a slotted hole must not run along the fasteners" => {
            "Ein Langloch darf nicht entlang der Verbindungsmittel laufen."
        }
        "a slotted hole in the middle needs three timbers" => {
            "Ein Langloch in der Mitte braucht mindestens drei Hölzer."
        }
        "a row must not run along the fasteners or along the other row" => {
            "Eine Reihe darf nicht entlang der Verbindungsmittel oder der anderen Reihe laufen."
        }
        "the corners must run round one notch: from the edge inwards and out again" => {
            "Die Ecken müssen um eine Aussparung herum laufen: vom Rand nach innen und wieder hinaus."
        }
        "the corners do not lie in one plane" => "Die Ecken liegen nicht in einer Ebene.",
        "a notch lies between 2 to 6 planes" => "Eine Aussparung liegt zwischen 2 bis 6 Ebenen.",
        "a notch along the whole side is a straight cut" => {
            "Eine Aussparung über die ganze Seite ist ein gerader Schnitt; dafür gibt es „kappen“."
        }
        "an inner corner needs a depth" => "Eine innere Ecke braucht eine Tiefe.",

        "a profile runs along a long edge" => "Ein Profil läuft an einer langen Kante.",
        "a slope along an edge is a chamfer" => "Eine Schräge an einer Kante ist eine Fase.",
        "a chamfer runs along a long edge" => "Eine Fase läuft an einer langen Kante.",
        "only a timber with a rectangular section has edges to chamfer" => {
            "Nur ein Holz mit rechteckigem Querschnitt hat Kanten, die sich fasen lassen."
        }
        "nothing is left of the chamfer between its ends" => {
            "Zwischen den Resten an den Enden bleibt von der Fase nichts übrig."
        }
        "a head opens to a long side" => "Ein Kopf öffnet sich zu einer Längsseite.",
        "only a timber has a head" => "Nur ein Holz hat einen Kopf.",
        "a notch opens to a long side" => "Eine Aussparung öffnet sich zu einer Längsseite.",
        "a notch needs a host and a guest" => {
            "Eine Ausklinkung braucht mindestens ein Holz, das sie aufnimmt, und eines, das sie ausformt."
        }
        other => other,
    }
}
