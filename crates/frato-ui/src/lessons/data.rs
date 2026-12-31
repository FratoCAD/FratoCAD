//! The lessons themselves: what the card says, what is typed and how a finished step is known. No code, so that
//! another lesson is another table. How one is written: `docs/specs/lessons.md`.

use frato_command::Text;

use super::built::{Built, FROM_WALLS, Kind, Measure, Want};
use super::goal::{Against, Goal, Joints, Lies, Part, Side, Told};
use crate::lists::ListTab;

/// One piece of work from an empty drawing to something that can be saved.
#[derive(Debug, PartialEq)]
pub(crate) struct Lesson {
    /// As the settings know it. It never changes.
    pub id: &'static str,
    pub name: Text,
    /// What somebody can do afterwards.
    pub gives: Text,
    pub minutes: u8,
    pub steps: &'static [Step],
    /// What was learned, in two or three lines.
    pub learned: Text,
    /// Where the manual goes on from here.
    pub goes_on: Text,
}

#[derive(Debug, PartialEq)]
pub(crate) struct Step {
    pub title: Text,
    /// At most three short sentences. The first one says what the step is good for.
    pub text: Text,
    pub done: Text,
    /// The command whose button is pointed to, and the line that does it. A step that is told in several parts has one
    /// of these for each.
    pub ways: &'static [Way],
    /// What is typed first if there is nothing yet that could be taken back.
    pub before: Option<Text>,
    pub goal: Goal,
}

/// `{post}` in a line or a text stands for the number of the part that a goal has found under this name.
#[derive(Debug, PartialEq)]
pub(crate) struct Way {
    pub command: Option<&'static str>,
    pub line: Option<Text>,
}

const fn built(name: &'static str, kind: Kind, values: &'static [Measure]) -> Built {
    Built {
        name,
        kind,
        values,
        takes_along: false,
    }
}

const fn value(at: &'static str, want: Want, en: &'static str, de: &'static str) -> Measure {
    Measure {
        at,
        want,
        was: None,
        changes: false,
        key: None,
        says: Text::new(en, de),
    }
}

impl Measure {
    const fn set_by(self, key: &'static str) -> Self {
        Self {
            key: Some(key),
            ..self
        }
    }

    const fn before(self, was: Want) -> Self {
        Self {
            was: Some(was),
            ..self
        }
    }

    const fn for_now(self) -> Self {
        Self {
            changes: true,
            ..self
        }
    }
}

const fn way(command: &'static str, en: &'static str, de: &'static str) -> Way {
    Way {
        command: Some(command),
        line: Some(Text::new(en, de)),
    }
}

pub(crate) static LESSONS: [Lesson; 3] = [FRAME, CARPORT, HOUSE];

/// By hand: the sill is 200 high, so the posts stand at 200 and end at 200 + 2000 = 2200, which is the lower edge of
/// the top plate. They reach from 100 to 200 and from 2800 to 2900: 100 are left at each end of the 3000.
const FRAME: Lesson = Lesson {
    id: "frame",
    name: Text::new("The first frame", "Der erste Rahmen"),
    gives: Text::new(
        "Draw, copy and join timbers, and take back what went wrong",
        "Hölzer zeichnen, kopieren und verbinden, Fehler zurücknehmen",
    ),
    minutes: 10,
    steps: &[
        Step {
            title: Text::new("Sill", "Schwelle"),
            text: Text::new(
                "Everything else stands on the sill. It starts at 0;0;0, runs 3000 along x and is 120 x 200. The button asks \
                 for one after the other; what fits already you confirm with Enter.",
                "Auf der Schwelle steht alles andere. Sie beginnt bei 0;0;0, läuft 3000 in Richtung x und ist 120 x 200. \
                 Der Knopf fragt eins nach dem anderen; was schon passt, bestätigst du mit Enter.",
            ),
            done: Text::new(
                "Done. The sill lies there.",
                "Geschafft. Die Schwelle liegt.",
            ),
            ways: &[way(
                "beam.create",
                "beam 0;0;0 x3000 120x200 name=Sill",
                "balken 0;0;0 x3000 120x200 name=Schwelle",
            )],
            before: None,
            goal: Goal::Part(Part {
                finds: &["sill"],
                lies: Lies::Lying,
                section: [120.0, 200.0],
                may_turn: false,
                length: 3000.0,
                against: &[Against {
                    side: Side::Ground,
                    of: "",
                    height: Text::new(
                        "The sill lies at a height of {is}, for this frame it belongs at {want}.",
                        "Die Schwelle liegt auf der Höhe {is}, für diesen Rahmen gehört sie auf {want}.",
                    ),
                    beside: Text::new("", ""),
                }],
                at: &[[0.0, 0.0, 0.0]],
                apart: None,
                only: false,
                thing: Text::new("The sill", "Die Schwelle"),
                needs: Text::new("this frame needs", "für diesen Rahmen brauchst du"),
            }),
        },
        Step {
            title: Text::new("Turn the view", "Bild drehen"),
            text: Text::new(
                "Only from all sides do you see whether something fits. Hold the mouse button that “orbits” according to \
                 the line below the model, and drag. Or click “top” under “View” on the left.",
                "Ob etwas passt, siehst du nur von allen Seiten. Halte im Modell die Maustaste, die unten in der \
                 Maushilfe „dreht die Ansicht“ heißt, und ziehe. Oder klicke links unter „Sicht“ auf „oben“.",
            ),
            done: Text::new(
                "Done. You see it from another side.",
                "Geschafft. Du siehst es von einer anderen Seite.",
            ),
            ways: &[],
            before: None,
            goal: Goal::Told(&[Told::Turned]),
        },
        Step {
            title: Text::new("Post", "Pfosten"),
            text: Text::new(
                "The post carries the top plate. It stands on the sill, 100 from its start: the sill is 200 high, so the \
                 post begins at 100;0;200. “z2000” means 2000 straight up.",
                "Der Pfosten trägt das Rähm. Er steht auf der Schwelle, 100 von ihrem Anfang: Die Schwelle ist 200 hoch, \
                 also beginnt er bei 100;0;200. „z2000“ heißt 2000 nach oben.",
            ),
            done: Text::new("Done. The post stands.", "Geschafft. Der Pfosten steht."),
            ways: &[way(
                "beam.create",
                "beam 100;0;200 z2000 100x100 name=Post",
                "balken 100;0;200 z2000 100x100 name=Pfosten",
            )],
            before: None,
            goal: Goal::Part(Part {
                finds: &["post"],
                at: &[[100.0, 0.0, 200.0]],
                ..POSTS
            }),
        },
        Step {
            title: Text::new("Copy", "Kopieren"),
            text: Text::new(
                "What is there already need not be drawn again. Copy the post to the other end, 2700 along the sill. \
                 “#{post}” is its number, “@” means “from there”.",
                "Was schon da ist, zeichnest du nicht noch einmal. Kopiere den Pfosten ans andere Ende, 2700 die \
                 Schwelle entlang. „#{post}“ ist seine Nummer, „@“ heißt „von dort aus“.",
            ),
            done: Text::new(
                "Done. Both posts stand.",
                "Geschafft. Beide Pfosten stehen.",
            ),
            ways: &[way(
                "modify.copy",
                "copy #{post} @2700;0;0",
                "kopieren #{post} @2700;0;0",
            )],
            before: None,
            goal: Goal::Part(Part {
                finds: &["post", "second"],
                at: &[[100.0, 0.0, 200.0], [2800.0, 0.0, 200.0]],
                apart: Some(Text::new(
                    "The posts are {is} apart, for the top plate it should be {want}.",
                    "Die Pfosten stehen {is} auseinander, für das Rähm brauchst du {want}.",
                )),
                only: true,
                ..POSTS
            }),
        },
        Step {
            title: Text::new("Top plate", "Rähm"),
            text: Text::new(
                "The top plate holds the posts together and carries the floor or the roof. It lies on both posts: they \
                 start at 200 and are 2000 high, so it begins above the sill at 0;0;2200.",
                "Das Rähm hält die Pfosten zusammen und trägt Decke oder Dach. Es liegt auf beiden Pfosten: Sie beginnen \
                 auf 200 und sind 2000 hoch, also beginnt es über der Schwelle bei 0;0;2200.",
            ),
            done: Text::new(
                "Done. The frame is closed.",
                "Geschafft. Der Rahmen ist zu.",
            ),
            ways: &[way(
                "beam.create",
                "beam 0;0;2200 x3000 120x200 name=\"Top plate\"",
                "balken 0;0;2200 x3000 120x200 name=Rähm",
            )],
            before: None,
            goal: Goal::Part(Part {
                finds: &["plate"],
                lies: Lies::Lying,
                section: [120.0, 200.0],
                may_turn: false,
                length: 3000.0,
                against: &[
                    ON_POST,
                    Against {
                        of: "second",
                        ..ON_POST
                    },
                ],
                at: &[[0.0, 0.0, 2200.0]],
                apart: None,
                only: false,
                thing: Text::new("The top plate", "Das Rähm"),
                needs: Text::new("this frame needs", "für diesen Rahmen brauchst du"),
            }),
        },
        Step {
            title: Text::new("Tenon", "Zapfen"),
            text: Text::new(
                "So far the timbers only touch. A tenon keeps the post in its place on the sill. The timber with the \
                 tenon comes first, then the one with the mortise.",
                "Bisher berühren sich die Hölzer nur. Ein Zapfen hält den Pfosten auf der Schwelle an seinem Platz. \
                 Zuerst kommt das Holz mit dem Zapfen, dann das mit dem Loch.",
            ),
            done: Text::new(
                "Done. The first tenon fits.",
                "Geschafft. Der erste Zapfen sitzt.",
            ),
            ways: &[way(
                "joint.tenon",
                "tenon #{post} #{sill}",
                "zapfen #{post} #{sill}",
            )],
            before: None,
            goal: Goal::Joints(Joints {
                between: &[["post", "sill"]],
                ..TENONS
            }),
        },
        Step {
            title: Text::new("All tenons", "Alle Zapfen"),
            text: Text::new(
                "One by one takes long with a whole wall; by contact the program finds all places itself. After the button \
                 press Enter for “by contact”, click all four timbers, then press Enter until the tenons are there.",
                "Einzeln dauert das bei einer ganzen Wand lange; nach Berührung findet das Programm alle Stellen selbst. \
                 Nach dem Knopf drückst du Enter für „nach Berührung“, klickst alle vier Hölzer an und drückst dann \
                 Enter, bis die Zapfen da sind.",
            ),
            done: Text::new(
                "Done. All four tenons fit.",
                "Geschafft. Alle vier Zapfen sitzen.",
            ),
            ways: &[way(
                "joint.tenon",
                "tenon elements=#{sill},#{post},#{second},#{plate}",
                "zapfen hölzer=#{sill},#{post},#{second},#{plate}",
            )],
            before: None,
            goal: Goal::Joints(Joints {
                between: &[
                    ["post", "sill"],
                    ["second", "sill"],
                    ["post", "plate"],
                    ["second", "plate"],
                ],
                at_once: Some(Text::new(
                    "All four tenons are made at once here: click the button, press Enter, click all four timbers, \
                     press Enter.",
                    "Hier entstehen alle vier Zapfen auf einmal: Knopf, Enter, alle vier Hölzer anklicken, Enter.",
                )),
                more: Some(Text::new(
                    "There are {is} tenons, this frame needs only {want}.",
                    "Es sind {is} Zapfen, dieser Rahmen braucht nur {want}.",
                )),
                ..TENONS
            }),
        },
        Step {
            title: Text::new("Look at the sizes", "Maße ansehen"),
            text: Text::new(
                "For cutting you need the length with its tenons. Click a post in the model. Its sizes and joints stand \
                 in the properties on the right, and you can change them there.",
                "Zum Zuschneiden brauchst du die Länge mit den Zapfen. Klicke im Modell einen Pfosten an. Rechts in den \
                 Eigenschaften stehen seine Maße und Verbindungen, dort kannst du sie auch ändern.",
            ),
            done: Text::new(
                "Done. There are its sizes.",
                "Geschafft. Da stehen die Maße.",
            ),
            ways: &[Way {
                command: None,
                line: Some(Text::new("select #{post}", "wählen #{post}")),
            }],
            before: None,
            goal: Goal::Told(&[Told::Chosen(&["post", "second"])]),
        },
        Step {
            title: Text::new("Back and on again", "Zurück und wieder vor"),
            text: Text::new(
                "Nothing you try out can break anything: every step can be taken back. Take the last one back, then do it \
                 again.",
                "Beim Ausprobieren geht nichts kaputt: Jeder Schritt lässt sich zurücknehmen. Nimm den letzten zurück, \
                 dann mach ihn wieder.",
            ),
            done: Text::new("Done.", "Geschafft."),
            ways: &[
                way("edit.undo", "undo", "rückgängig"),
                way("edit.redo", "redo", "wiederholen"),
            ],
            before: Some(Text::new(
                "attributes #{post} comment=Test",
                "attribute #{post} bemerkung=Probe",
            )),
            goal: Goal::Told(&[Told::Ran("edit.undo"), Told::Ran("edit.redo")]),
        },
    ],
    learned: Text::new(
        "You can draw timbers with exact sizes, copy them and join them. You know where a timber shows its sizes, and \
         that every step can be taken back. The frame is an ordinary drawing: save it or go on with it.",
        "Du kannst Hölzer mit genauen Maßen zeichnen, kopieren und verbinden. Du weißt, wo ein Holz seine Maße zeigt und \
         dass sich jeder Schritt zurücknehmen lässt. Der Rahmen ist eine gewöhnliche Zeichnung: Speichere ihn oder mach \
         daran weiter.",
    ),
    goes_on: Text::new(
        "In the manual, “First steps” and then “Design” go on from here.",
        "Im Handbuch geht es mit „Erste Schritte“ und dann „Konstruieren“ weiter.",
    ),
};

/// By hand: the front posts are as long as the clear height, 2400. The rear ones stand 5000 - 140 = 4860 further back, so
/// they are 4860 x tan 8° = 683.0 longer. More of it in the test and in `docs/specs/lessons.md`.
const CARPORT: Lesson = Lesson {
    id: "carport",
    name: Text::new("A carport", "Ein Carport"),
    gives: Text::new(
        "Build a carport from a few values, change it, check it and get its lists",
        "Ein Carport aus wenigen Werten bauen, ändern, prüfen und auflisten",
    ),
    minutes: 10,
    steps: &[
        Step {
            title: Text::new("Carport", "Carport"),
            text: Text::new(
                "Two corners and a height are enough: posts, purlins, braces and rafters come with all their joints. \
                 The carport is 6000 long and 5000 deep.",
                "Zwei Ecken und eine Höhe reichen: Pfosten, Pfetten, Kopfbänder und Sparren kommen mit allen \
                 Verbindungen. Das Carport ist 6000 lang und 5000 tief.",
            ),
            done: Text::new("Done. The carport stands.", "Geschafft. Das Carport steht."),
            ways: &[way(
                "canopy.create",
                "carport 0;0 6000;5000 height=2250",
                "carport 0;0 6000;5000 höhe=2250",
            )],
            before: None,
            goal: Goal::Built(&[built(
                "carport",
                Kind::Carport,
                &[
                    value(
                        "",
                        Want::Way([1.0, 0.0]),
                        "The purlins of this carport do not run along x. Drawn from its first \
                         corner at 0;0 to 6000;5000 they do.",
                        "Die Pfetten dieses Carports laufen nicht in Richtung x. Gezeichnet \
                         von der ersten Ecke bei 0;0 nach 6000;5000 tun sie das.",
                    )
                    .set_by("angle"),
                    value(
                        "/start",
                        Want::Place([0.0, 0.0, 0.0]),
                        "The carport begins at {is}. In this lesson its place is {want}.",
                        "Das Carport beginnt bei {is}. In dieser Übung ist der Platz \
                         {want}.",
                    )
                    .set_by("start")
                    .for_now(),
                    value(
                        "/length",
                        Want::Length(6000.0),
                        "The carport is {is} long, for this lesson it should be {want}.",
                        "Das Carport ist {is} lang, für diese Übung sollen es {want} \
                         sein.",
                    )
                    .set_by("length"),
                    value(
                        "/depth",
                        Want::Length(5000.0),
                        "The carport is {is} deep, for this lesson it should be {want}.",
                        "Das Carport ist {is} tief, für diese Übung sollen es {want} \
                         sein.",
                    )
                    .set_by("depth"),
                    value(
                        "/height",
                        Want::Length(2250.0),
                        "The carport is {is} high under the purlin, here it should be \
                         {want}.",
                        "Das Carport ist unter der Pfette {is} hoch, hier sollen es {want} \
                         sein.",
                    )
                    .set_by("height")
                    .for_now(),
                    value(
                        "",
                        Want::Whole,
                        "A timber of the carport was deleted or moved by itself.",
                        "Ein Holz des Carports wurde einzeln gelöscht oder verschoben.",
                    ),
                ],
            )]),
        },
        Step {
            title: Text::new("Look at it", "Ansehen"),
            text: Text::new(
                "From above you see whether posts and rafters are spread evenly. At an angle you see how the timbers \
                 meet.",
                "Von oben siehst du, ob Pfosten und Sparren gleichmäßig verteilt sind. Schräg siehst du, wie die \
                 Hölzer zusammenkommen.",
            ),
            done: Text::new(
                "Done. You know it from two sides.",
                "Geschafft. Du kennst es von zwei Seiten.",
            ),
            ways: &[
                way("view.top", "top", "oben"),
                way("view.space", "space", "schräg"),
            ],
            before: None,
            goal: Goal::Told(&[Told::Ran("view.top"), Told::Slanted]),
        },
        Step {
            title: Text::new("Higher", "Höher"),
            text: Text::new(
                "A van needs more height. You change one number and not every post: under the front purlin it should \
                 be 2400.",
                "Ein Transporter braucht mehr Höhe. Du änderst eine Zahl und nicht jeden Pfosten: Unter der vorderen \
                 Pfette sollen es 2400 sein.",
            ),
            done: Text::new(
                "Done. All posts are 150 longer, and the joints came along.",
                "Geschafft. Alle Pfosten sind 150 länger, die Verbindungen sind mitgegangen.",
            ),
            ways: &[way(
                "canopy.edit",
                "carportdata {carport} height=2400",
                "carportdaten {carport} höhe=2400",
            )],
            before: None,
            goal: Goal::Built(&[built(
                "carport",
                Kind::Carport,
                &[value(
                    "/height",
                    Want::Length(2400.0),
                    "The carport is {is} high under the purlin, here it should be \
                     {want}.",
                    "Das Carport ist unter der Pfette {is} hoch, hier sollen es {want} \
                     sein.",
                )
                .set_by("height")
                .before(Want::Length(2250.0))],
            )]),
        },
        Step {
            title: Text::new("Steeper, on eight posts", "Steiler, auf acht Pfosten"),
            text: Text::new(
                "Several values fit into one line: 8 degrees of pitch and 4 posts in each row. The front height \
                 stays, the rear posts become longer.",
                "In eine Zeile passen mehrere Werte: 8 Grad Neigung und 4 Pfosten je Reihe. Vorn bleibt die Höhe, \
                 hinten werden die Pfosten länger.",
            ),
            done: Text::new(
                "Done. There are eight posts now, each with its braces.",
                "Geschafft. Jetzt sind es acht Pfosten, jeder mit seinen Kopfbändern.",
            ),
            ways: &[way(
                "canopy.edit",
                "carportdata {carport} pitch=8 posts=4",
                "carportdaten {carport} dachneigung=8 posts=4",
            )],
            before: None,
            goal: Goal::Built(&[built(
                "carport",
                Kind::Carport,
                &[
                    value(
                        "/pitch",
                        Want::Angle(8.0),
                        "The roof has a pitch of {is} degrees, here it should be {want}.",
                        "Das Dach hat {is} Grad Neigung, hier sollen es {want} sein.",
                    )
                    .set_by("pitch")
                    .before(Want::Angle(5.0)),
                    value(
                        "/posts",
                        Want::Count(4),
                        "There are {is} posts in each row, here it should be {want}.",
                        "In jeder Reihe stehen {is} Pfosten, hier sollen es {want} sein.",
                    )
                    .set_by("posts")
                    .before(Want::Count(3)),
                ],
            )]),
        },
        Step {
            title: Text::new("Move", "Verschieben"),
            text: Text::new(
                "The carport should stand 1000 further along x, away from the boundary. It moves as one piece and \
                 can still be changed.",
                "Das Carport soll 1000 weiter in Richtung x stehen, weg von der Grenze. Es geht als Ganzes mit und \
                 lässt sich weiter ändern.",
            ),
            done: Text::new(
                "Done. It stands at its new place.",
                "Geschafft. Es steht am neuen Platz.",
            ),
            ways: &[way(
                "modify.move",
                "move all x 1000",
                "schieben alle x 1000",
            )],
            before: None,
            goal: Goal::Built(&[built(
                "carport",
                Kind::Carport,
                &[value(
                    "/start",
                    Want::Place([1000.0, 0.0, 0.0]),
                    "The carport begins at {is}. In this lesson its place is {want}.",
                    "Das Carport beginnt bei {is}. In dieser Übung ist der Platz \
                     {want}.",
                )
                .set_by("start")
                .before(Want::Place([0.0, 0.0, 0.0]))],
            )]),
        },
        Step {
            title: Text::new("Check", "Prüfen"),
            text: Text::new(
                "Check before you cut: does one timber lie in another? The list at the bottom tells what was found, \
                 and a click on a line shows the place.",
                "Prüfe vor dem Zuschnitt: Steckt ein Holz im anderen? Unten in der Liste steht, was gefunden wurde, \
                 und ein Klick auf eine Zeile zeigt die Stelle.",
            ),
            done: Text::new(
                "Done. The check is through.",
                "Geschafft. Die Prüfung ist durch.",
            ),
            ways: &[way("model.check", "clash", "kollision")],
            before: None,
            goal: Goal::Told(&[Told::Ran("model.check")]),
        },
        Step {
            title: Text::new("Numbers", "Nummern"),
            text: Text::new(
                "Every timber gets a number that you also find on the lists. Timbers that are alike share one.",
                "Jedes Holz bekommt eine Nummer, die auch in den Listen steht. Gleiche Hölzer teilen sich eine.",
            ),
            done: Text::new(
                "Done. All timbers have a number.",
                "Geschafft. Alle Hölzer haben eine Nummer.",
            ),
            ways: &[way(
                "list.number",
                "number purpose=production",
                "nummern zweck=produktion",
            )],
            before: None,
            goal: Goal::Numbered,
        },
        Step {
            title: Text::new("Lists", "Listen"),
            text: Text::new(
                "The lists are at the bottom under “Part lists”. The production list has every timber with its \
                 number; for the sawmill choose “Order list” there.",
                "Unten unter „Stücklisten“ stehen die Listen. In der Produktionsliste steht jedes Holz mit seiner \
                 Nummer; fürs Sägewerk wählst du dort „Bestellliste“.",
            ),
            done: Text::new(
                "Done. There are the lists.",
                "Geschafft. Da sind die Listen.",
            ),
            ways: &[Way {
                command: None,
                line: Some(Text::new("part lists", "stücklisten")),
            }],
            before: None,
            goal: Goal::Told(&[Told::Opened(ListTab::Parts)]),
        },
    ],
    learned: Text::new(
        "A carport is changed by its values and not timber by timber, and the joints come along. First check, then \
         number, then the lists.",
        "Ein Carport änderst du über seine Werte und nicht Holz für Holz, die Verbindungen gehen mit. Erst prüfen, \
         dann nummerieren, dann die Listen.",
    ),
    goes_on: Text::new(
        "In the manual, “A carport” goes on from here: there you build one timber by timber.",
        "Im Handbuch geht es mit „Ein Carport“ weiter: Dort baust du eines Holz für Holz.",
    ),
};

/// By hand: outside of the line lie 15 of sheathing and 160 of studs, so the frame is 175 larger on each side. Joists of 240
/// and 22 of boards on walls of 2500 make 2762. More of it in the test and in `docs/specs/lessons.md`.
const HOUSE: Lesson = Lesson {
    id: "house",
    name: Text::new("A small house", "Ein kleines Haus"),
    gives: Text::new(
        "Draw walls with door and window, floor and roof, and change the whole house",
        "Wände mit Tür und Fenster, Decke und Dach zeichnen und das ganze Haus ändern",
    ),
    minutes: 20,
    steps: &[
        Step {
            title: Text::new("First wall", "Erste Wand"),
            text: Text::new(
                "A wall comes with studs, plates and sheathing. It begins at the fixed point 0;0;0, and “x6000” \
                 counts from there; its body lies on the right of this line.",
                "Eine Wand kommt mit Ständern, Schwelle, Rähm und Beplankung. Sie beginnt am festen Punkt 0;0;0, und \
                 „x6000“ zählt von dort; ihr Körper liegt rechts von dieser Linie.",
            ),
            done: Text::new(
                "Done. The first wall stands.",
                "Geschafft. Die erste Wand steht.",
            ),
            ways: &[way(
                "wall.create",
                "wall 0;0;0 x6000 height=2500",
                "wand 0;0;0 x6000 höhe=2500",
            )],
            before: None,
            goal: Goal::Built(&[built(
                "front",
                Kind::Wall,
                &[
                    ON_GROUND,
                    value(
                        "",
                        Want::Way([1.0, 0.0]),
                        "The first wall should run along x: that way it lies outside, on \
                         the right of its line.",
                        "Die erste Wand soll in Richtung x laufen: Dann liegt sie außen, \
                         rechts von ihrer Linie.",
                    )
                    .set_by("start"),
                    value(
                        "/start",
                        Want::Point([0.0, 0.0]),
                        "The wall begins at {is}, for this house it should be {want}.",
                        "Die Wand beginnt bei {is}, für dieses Haus soll es {want} sein.",
                    )
                    .set_by("start"),
                    value(
                        "/end",
                        Want::Point([6000.0, 0.0]),
                        "The wall ends at {is}, for this house it should be {want}.",
                        "Die Wand endet bei {is}, für dieses Haus soll es {want} sein.",
                    )
                    .set_by("end")
                    .for_now(),
                    WALL_HIGH,
                    OUTSIDE,
                ],
            )]),
        },
        Step {
            title: Text::new("Three more walls", "Drei weitere Wände"),
            text: Text::new(
                "Go round the house, each wall begins where the last one ended: 4000 along y, 6000 back, 4000 back. \
                 “x-6000” goes against the direction x.",
                "Geh ums Haus herum, jede Wand beginnt am Ende der letzten: 4000 in Richtung y, 6000 zurück, 4000 \
                 zurück. „x-6000“ geht gegen die Richtung x.",
            ),
            done: Text::new(
                "Done. The house is closed, and the corners fit.",
                "Geschafft. Das Haus ist zu, und die Ecken passen.",
            ),
            ways: &[
                way(
                    "wall.create",
                    "wall 6000;0;0 y4000 height=2500",
                    "wand 6000;0;0 y4000 höhe=2500",
                ),
                way(
                    "wall.create",
                    "wall 6000;4000;0 x-6000 height=2500",
                    "wand 6000;4000;0 x-6000 höhe=2500",
                ),
                way(
                    "wall.create",
                    "wall 0;4000;0 y-4000 height=2500",
                    "wand 0;4000;0 y-4000 höhe=2500",
                ),
            ],
            before: None,
            goal: Goal::Built(&[
                built(
                    "right",
                    Kind::Wall,
                    &[
                        ON_GROUND,
                        value(
                            "",
                            Want::Way([0.0, 1.0]),
                            "This wall runs the other way. Go round the house: the wall lies \
                             on the right of its line, so it stays outside.",
                            "Diese Wand läuft anders herum. Geh ums Haus herum: Die Wand liegt \
                             rechts von ihrer Linie, so bleibt sie außen.",
                        )
                        .set_by("start"),
                        value(
                            "/start",
                            Want::Point([6000.0, 0.0]),
                            "The wall begins at {is}, for this house it should be {want}.",
                            "Die Wand beginnt bei {is}, für dieses Haus soll es {want} sein.",
                        )
                        .set_by("start")
                        .for_now(),
                        value(
                            "/end",
                            Want::Point([6000.0, 4000.0]),
                            "The wall ends at {is}, for this house it should be {want}.",
                            "Die Wand endet bei {is}, für dieses Haus soll es {want} sein.",
                        )
                        .set_by("end")
                        .for_now(),
                        WALL_HIGH,
                        OUTSIDE,
                    ],
                ),
                built(
                    "back",
                    Kind::Wall,
                    &[
                        ON_GROUND,
                        value(
                            "",
                            Want::Way([-1.0, 0.0]),
                            "This wall runs the other way. Go round the house: the wall lies \
                             on the right of its line, so it stays outside.",
                            "Diese Wand läuft anders herum. Geh ums Haus herum: Die Wand liegt \
                             rechts von ihrer Linie, so bleibt sie außen.",
                        )
                        .set_by("start"),
                        value(
                            "/start",
                            Want::Point([6000.0, 4000.0]),
                            "The wall begins at {is}, for this house it should be {want}.",
                            "Die Wand beginnt bei {is}, für dieses Haus soll es {want} sein.",
                        )
                        .set_by("start")
                        .for_now(),
                        value(
                            "/end",
                            Want::Point([0.0, 4000.0]),
                            "The wall ends at {is}, for this house it should be {want}.",
                            "Die Wand endet bei {is}, für dieses Haus soll es {want} sein.",
                        )
                        .set_by("end"),
                        WALL_HIGH,
                        OUTSIDE,
                    ],
                ),
                built(
                    "left",
                    Kind::Wall,
                    &[
                        ON_GROUND,
                        value(
                            "",
                            Want::Way([0.0, -1.0]),
                            "This wall runs the other way. Go round the house: the wall lies \
                             on the right of its line, so it stays outside.",
                            "Diese Wand läuft anders herum. Geh ums Haus herum: Die Wand liegt \
                             rechts von ihrer Linie, so bleibt sie außen.",
                        )
                        .set_by("start"),
                        value(
                            "/start",
                            Want::Point([0.0, 4000.0]),
                            "The wall begins at {is}, for this house it should be {want}.",
                            "Die Wand beginnt bei {is}, für dieses Haus soll es {want} sein.",
                        )
                        .set_by("start"),
                        value(
                            "/end",
                            Want::Point([0.0, 0.0]),
                            "The wall ends at {is}, for this house it should be {want}.",
                            "Die Wand endet bei {is}, für dieses Haus soll es {want} sein.",
                        )
                        .set_by("end"),
                        WALL_HIGH,
                        OUTSIDE,
                    ],
                ),
            ]),
        },
        Step {
            title: Text::new("Door", "Tür"),
            text: Text::new(
                "The door goes into the first wall, 1000 from its start; studs and lintel come along. With the button: \
                 answer “Place on the wall” with 1000;0;0, and choose “Door” under “Kind”.",
                "Die Tür kommt in die erste Wand, 1000 von ihrem Anfang; Ständer und Sturz kommen mit. Mit dem Knopf: Bei \
                 „Stelle an der Wand“ gibst du 1000;0;0 ein, und bei „Art“ wählst du „Tür“.",
            ),
            done: Text::new("Done. There is the door.", "Geschafft. Da ist die Tür."),
            ways: &[way("wall.opening", "door {front} 1000", "tür {front} 1000")],
            before: None,
            goal: Goal::Built(&[built(
                "door",
                Kind::Opening,
                &[
                    value(
                        "/kind",
                        Want::Word("door"),
                        "This is an opening for a window, here a door comes first.",
                        "Das ist eine Öffnung für ein Fenster, hier kommt zuerst eine \
                         Tür.",
                    ),
                    value(
                        "/wall",
                        Want::Of("front"),
                        "This one is in another wall. It belongs in the first one.",
                        "Das hier ist in einer anderen Wand. Es gehört in die erste.",
                    ),
                    value(
                        "/position",
                        Want::Length(1000.0),
                        "The door begins {is} from the start of the wall, here it should \
                         be {want}.",
                        "Die Tür beginnt {is} vom Anfang der Wand, hier sollen es {want} \
                         sein.",
                    )
                    .set_by("position"),
                ],
            )]),
        },
        Step {
            title: Text::new("Window", "Fenster"),
            text: Text::new(
                "The window goes into the same wall, 3000 from its start; with the button the place is 3000;0;0. A \
                 usual size is taken, you can change it later.",
                "Das Fenster kommt in dieselbe Wand, 3000 von ihrem Anfang; mit dem Knopf ist die Stelle 3000;0;0. Es \
                 bekommt ein übliches Maß, das kannst du später ändern.",
            ),
            done: Text::new("Done. The window is in.", "Geschafft. Das Fenster sitzt."),
            ways: &[way(
                "windows.create",
                "window {front} 3000",
                "fenster {front} 3000",
            )],
            before: None,
            goal: Goal::Built(&[built(
                "window",
                Kind::Opening,
                &[
                    value(
                        "/kind",
                        Want::Word("window"),
                        "This is an opening for a door, here a window is needed.",
                        "Das ist eine Öffnung für eine Tür, hier brauchst du ein Fenster.",
                    ),
                    value(
                        "/wall",
                        Want::Of("front"),
                        "This one is in another wall. It belongs in the first one.",
                        "Das hier ist in einer anderen Wand. Es gehört in die erste.",
                    ),
                    value(
                        "/position",
                        Want::Length(3000.0),
                        "The window begins {is} from the start of the wall, here it should \
                         be {want}.",
                        "Das Fenster beginnt {is} vom Anfang der Wand, hier sollen es \
                         {want} sein.",
                    )
                    .set_by("position")
                    .for_now(),
                ],
            )]),
        },
        Step {
            title: Text::new("Floor", "Decke"),
            text: Text::new(
                "The floor lies on all four walls and holds them together. “All” means all walls; joists and boards \
                 come along.",
                "Die Decke liegt auf allen vier Wänden und hält sie zusammen. „Alle“ meint alle Wände; Balken und \
                 Platten kommen mit.",
            ),
            done: Text::new(
                "Done. The floor lies on the walls.",
                "Geschafft. Die Decke liegt auf den Wänden.",
            ),
            ways: &[way("floor.create", "floor all", "decke alle")],
            before: None,
            goal: Goal::Built(&[built(
                "floor",
                Kind::Floor,
                &[
                    value(
                        "/bottom",
                        Want::Length(2500.0),
                        "The floor lies at a height of {is}, the walls end at {want}.",
                        "Die Decke liegt auf der Höhe {is}, die Wände enden auf {want}.",
                    )
                    .set_by(FROM_WALLS),
                    value(
                        "/corners",
                        Want::Over([6000.0, 4000.0]),
                        "The floor is {is}, over all four walls it is {want}.",
                        "Die Decke ist {is} groß, über alle vier Wände sind es {want}.",
                    )
                    .set_by(FROM_WALLS)
                    .for_now(),
                    FLOOR_OVER.for_now(),
                ],
            )]),
        },
        Step {
            title: Text::new("Roof", "Dach"),
            text: Text::new(
                "The roof goes over the whole house with a pitch of 40 degrees. The ridge runs along the long side \
                 by itself.",
                "Das Dach geht über das ganze Haus und ist 40 Grad steil. Der First läuft von selbst längs der \
                 langen Seite.",
            ),
            done: Text::new("Done. The roof is on.", "Geschafft. Das Dach ist drauf."),
            ways: &[way("roof.create", "roof all 40", "dach alle 40")],
            before: None,
            goal: Goal::Built(&[built(
                "roof",
                Kind::Roof,
                &[
                    value(
                        "/surfaces",
                        Want::Entries(2),
                        "The roof has {is} surfaces, here it should be {want}: a gable \
                         roof.",
                        "Das Dach hat {is} Flächen, hier sollen es {want} sein: ein \
                         Satteldach.",
                    ),
                    value(
                        "/corners",
                        Want::Over([6000.0, 4000.0]),
                        "The roof covers {is}, the whole house is {want}.",
                        "Das Dach geht über {is}, das ganze Haus ist {want} groß.",
                    )
                    .set_by(FROM_WALLS)
                    .for_now(),
                    ROOF_OVER.for_now(),
                    value(
                        "/sides/0/level/wall",
                        Want::OnFloor,
                        "The roof begins at a height of {is}, the floor ends at {want}.",
                        "Das Dach beginnt auf der Höhe {is}, die Decke endet auf {want}.",
                    )
                    .set_by(FROM_WALLS),
                    value(
                        "/surfaces/0/pitch",
                        Want::Angle(40.0),
                        "The roof has a pitch of {is} degrees, here it should be {want}.",
                        "Das Dach hat {is} Grad Neigung, hier sollen es {want} sein.",
                    )
                    .set_by("pitch")
                    .for_now(),
                    value(
                        "/surfaces/1/pitch",
                        Want::Angle(40.0),
                        "The roof has a pitch of {is} degrees, here it should be {want}.",
                        "Das Dach hat {is} Grad Neigung, hier sollen es {want} sein.",
                    )
                    .set_by("pitch")
                    .for_now(),
                ],
            )]),
        },
        Step {
            title: Text::new("Gables", "Giebel"),
            text: Text::new(
                "Between floor and roof the two short sides are still open. This command puts a wall on the floor \
                 there, cut to the slope of the roof.",
                "Zwischen Decke und Dach sind die beiden kurzen Seiten noch offen. Dieser Befehl stellt dort eine \
                 Wand auf die Decke, passend zur Dachschräge.",
            ),
            done: Text::new(
                "Done. The gables are closed.",
                "Geschafft. Die Giebel sind zu.",
            ),
            ways: &[way("wall.above", "wallabove", "wandauf")],
            before: None,
            goal: Goal::Built(&[
                built(
                    "gable",
                    Kind::Wall,
                    &[
                        GABLE_FOOT,
                        value(
                            "",
                            Want::Way([0.0, 1.0]),
                            "This wall does not close a gable.",
                            "Diese Wand schließt keinen Giebel.",
                        ),
                        gable_over(6000.0).for_now(),
                    ],
                ),
                built(
                    "other_gable",
                    Kind::Wall,
                    &[
                        GABLE_FOOT,
                        value(
                            "",
                            Want::Way([0.0, -1.0]),
                            "This wall does not close a gable.",
                            "Diese Wand schließt keinen Giebel.",
                        ),
                        gable_over(0.0),
                    ],
                ),
            ]),
        },
        Step {
            title: Text::new("Steeper", "Steiler"),
            text: Text::new(
                "The roof has values of its own. Change its pitch to 45 degrees and watch the gables: they follow.",
                "Das Dach hat eigene Werte. Ändere seine Neigung auf 45 Grad und achte auf die Giebel: Sie gehen mit.",
            ),
            done: Text::new(
                "Done. Rafters and gables fit again.",
                "Geschafft. Sparren und Giebel passen wieder.",
            ),
            ways: &[way(
                "roof.edit",
                "roofdata {roof} pitch=45",
                "dachdaten {roof} dachneigung=45",
            )],
            before: None,
            goal: Goal::Built(&[built(
                "roof",
                Kind::Roof,
                &[
                    value(
                        "/surfaces/0/pitch",
                        Want::Angle(45.0),
                        "The roof has a pitch of {is} degrees, here it should be {want}.",
                        "Das Dach hat {is} Grad Neigung, hier sollen es {want} sein.",
                    )
                    .set_by("pitch")
                    .before(Want::Angle(40.0)),
                    value(
                        "/surfaces/1/pitch",
                        Want::Angle(45.0),
                        "The roof has a pitch of {is} degrees, here it should be {want}.",
                        "Das Dach hat {is} Grad Neigung, hier sollen es {want} sein.",
                    )
                    .set_by("pitch")
                    .before(Want::Angle(40.0)),
                ],
            )]),
        },
        Step {
            title: Text::new("Move the window", "Fenster versetzen"),
            text: Text::new(
                "The window should stand 500 further to the right, that is 3500 from the start of the wall. The \
                 studs make room by themselves.",
                "Das Fenster soll 500 weiter rechts sitzen, also 3500 vom Anfang der Wand. Die Ständer machen von \
                 selbst Platz.",
            ),
            done: Text::new(
                "Done. The window is at its new place.",
                "Geschafft. Das Fenster sitzt am neuen Platz.",
            ),
            ways: &[Way {
                command: None,
                line: Some(Text::new(
                    "opening opening={window} position=3500",
                    "öffnung öffnung={window} position=3500",
                )),
            }],
            before: None,
            goal: Goal::Built(&[built(
                "window",
                Kind::Opening,
                &[value(
                    "/position",
                    Want::Length(3500.0),
                    "The window begins {is} from the start of the wall, here it should \
                     be {want}.",
                    "Das Fenster beginnt {is} vom Anfang der Wand, hier sollen es \
                     {want} sein.",
                )
                .set_by("position")
                .before(Want::Length(3000.0))],
            )]),
        },
        Step {
            title: Text::new("A longer house", "Das Haus länger"),
            text: Text::new(
                "The house should be 300 longer, so the second wall goes from 6000 to 6300. “take_along” takes \
                 floor, gable and roof with it.",
                "Das Haus soll 300 länger werden, also rückt die zweite Wand von 6000 auf 6300. „mitnehmen“ nimmt \
                 Decke, Giebel und Dach mit.",
            ),
            done: Text::new(
                "Done. The whole house has become longer.",
                "Geschafft. Das ganze Haus ist länger geworden.",
            ),
            ways: &[Way {
                command: None,
                line: Some(Text::new(
                    "walldata {right} start=6300;0 end=6300;4000 take_along=yes",
                    "wanddaten {right} anfangspunkt=6300;0 endpunkt=6300;4000 mitnehmen=ja",
                )),
            }],
            before: None,
            goal: Goal::Built(&[
                Built {
                    takes_along: true,
                    ..built(
                        "right",
                        Kind::Wall,
                        &[
                            value(
                                "/start",
                                Want::Point([6300.0, 0.0]),
                                "The wall begins at {is}, it should be {want} now.",
                                "Die Wand beginnt bei {is}, jetzt soll es {want} sein.",
                            )
                            .set_by("start")
                            .before(Want::Point([6000.0, 0.0])),
                            value(
                                "/end",
                                Want::Point([6300.0, 4000.0]),
                                "The wall ends at {is}, it should be {want} now.",
                                "Die Wand endet bei {is}, jetzt soll es {want} sein.",
                            )
                            .set_by("end")
                            .before(Want::Point([6000.0, 4000.0])),
                        ],
                    )
                },
                Built {
                    takes_along: true,
                    ..built(
                        "front",
                        Kind::Wall,
                        &[value(
                            "/end",
                            Want::Point([6300.0, 0.0]),
                            "The wall ends at {is}, it should be {want} now.",
                            "Die Wand endet bei {is}, jetzt soll es {want} sein.",
                        )
                        .set_by("end")
                        .before(Want::Point([6000.0, 0.0]))],
                    )
                },
                Built {
                    takes_along: true,
                    ..built(
                        "back",
                        Kind::Wall,
                        &[value(
                            "/start",
                            Want::Point([6300.0, 4000.0]),
                            "The wall begins at {is}, it should be {want} now.",
                            "Die Wand beginnt bei {is}, jetzt soll es {want} sein.",
                        )
                        .set_by("start")
                        .before(Want::Point([6000.0, 4000.0]))],
                    )
                },
                built(
                    "floor",
                    Kind::Floor,
                    &[
                        value(
                            "/corners",
                            Want::Over([6300.0, 4000.0]),
                            "The floor stayed behind: it is {is}, the walls need {want}.",
                            "Die Decke ist stehen geblieben: Sie ist {is} groß, die Wände \
                             brauchen {want}.",
                        )
                        .set_by(FROM_WALLS),
                        Measure {
                            want: Want::Middle([3150.0, 2000.0]),
                            ..FLOOR_OVER
                        },
                    ],
                ),
                built(
                    "roof",
                    Kind::Roof,
                    &[
                        value(
                            "/corners",
                            Want::Over([6300.0, 4000.0]),
                            "The roof stayed behind: it covers {is}, the walls need {want}.",
                            "Das Dach ist stehen geblieben: Es geht über {is}, die Wände \
                             brauchen {want}.",
                        )
                        .set_by(FROM_WALLS),
                        Measure {
                            want: Want::Middle([3150.0, 2000.0]),
                            ..ROOF_OVER
                        },
                    ],
                ),
                built("gable", Kind::Wall, &[GABLE_WAY, gable_over(6300.0)]),
            ]),
        },
    ],
    learned: Text::new(
        "0;0;0 is a fixed point, x4000 counts from the last one, and a wall lies on the right of its line. Walls, \
         floor and roof have values of their own, and what belongs to them follows.",
        "0;0;0 ist ein fester Punkt, x4000 zählt vom letzten aus, und eine Wand liegt rechts von ihrer Linie. Wände, \
         Decke und Dach haben eigene Werte, und was dazugehört, geht mit.",
    ),
    goes_on: Text::new(
        "In the manual, “Walls and roofs” goes on from here.",
        "Im Handbuch geht es mit „Wände und Dächer“ weiter.",
    ),
};

const FLOOR_OVER: Measure = value(
    "/corners",
    Want::Middle([3000.0, 2000.0]),
    "The floor does not lie over the walls: its middle is at {is}.",
    "Die Decke liegt nicht über den Wänden: Ihre Mitte ist bei {is}.",
)
.set_by(FROM_WALLS);

const ROOF_OVER: Measure = value(
    "/corners",
    Want::Middle([3000.0, 2000.0]),
    "The roof does not lie over the walls: its middle is at {is}.",
    "Das Dach liegt nicht über den Wänden: Seine Mitte ist bei {is}.",
)
.set_by(FROM_WALLS);

const GABLE_FOOT: Measure = value(
    "/base",
    Want::OnFloor,
    "The wall begins at a height of {is}. A gable stands on the floor, at {want}.",
    "Die Wand beginnt auf der Höhe {is}. Ein Giebel steht auf der Decke, auf {want}.",
)
.set_by("base");

/// The gable over the second wall, so that a line can turn it the way it has to run.
const GABLE_WAY: Measure = value(
    "",
    Want::Way([0.0, 1.0]),
    "This wall does not close a gable.",
    "Diese Wand schließt keinen Giebel.",
);

/// Over the middle of a short side.
const fn gable_over(x: f64) -> Measure {
    value(
        "",
        Want::Middle([x, 2000.0]),
        "The gable does not stand over its wall: its middle is at {is}, here it should be {want}.",
        "Der Giebel steht nicht über seiner Wand: Seine Mitte ist bei {is}, hier soll sie bei {want} sein.",
    )
    .set_by("start")
}

/// The walls of the house at the foot of it.
const ON_GROUND: Measure = value(
    "/base",
    Want::Length(0.0),
    "The wall begins at a height of {is}, here it should stand at \
     {want}.",
    "Die Wand beginnt auf der Höhe {is}, hier soll sie auf {want} \
     stehen.",
)
.set_by("base");

/// All of them are as high.
const WALL_HIGH: Measure = value(
    "/height",
    Want::Length(2500.0),
    "The wall is {is} high, for this house it should be {want}.",
    "Die Wand ist {is} hoch, für dieses Haus sollen es {want} sein.",
)
.set_by("height");

/// Drawn around the house to the left, a wall lies outside of its line.
const OUTSIDE: Measure = value(
    "/side",
    Want::Word("right"),
    "The wall lies on the other side of its line, so it would stand in \
     the room.",
    "Die Wand liegt auf der anderen Seite ihrer Linie und stünde damit \
     im Raum.",
)
.set_by("side");

const POSTS: Part = Part {
    finds: &[],
    lies: Lies::Standing,
    section: [100.0, 100.0],
    may_turn: false,
    length: 2000.0,
    against: &[Against {
        side: Side::On,
        of: "sill",
        height: Text::new(
            "The post starts at a height of {is}, the top of the sill is at {want}.",
            "Der Pfosten beginnt auf der Höhe {is}, die Oberkante der Schwelle liegt auf {want}.",
        ),
        beside: Text::new(
            "The post stands {is} beside the sill, all of it should stand on it.",
            "Der Pfosten steht um {is} neben der Schwelle, er soll ganz darauf stehen.",
        ),
    }],
    at: &[],
    apart: None,
    only: false,
    thing: Text::new("The post", "Der Pfosten"),
    needs: Text::new("the top plate needs", "für das Rähm brauchst du"),
};

const ON_POST: Against = Against {
    side: Side::On,
    of: "post",
    height: Text::new(
        "The top plate lies at a height of {is}, the posts end at {want}.",
        "Das Rähm liegt auf der Höhe {is}, die Pfosten enden auf {want}.",
    ),
    beside: Text::new(
        "The top plate lies {is} beside a post, it should lie on both.",
        "Das Rähm liegt um {is} neben einem Pfosten, es soll auf beiden liegen.",
    ),
};

const TENONS: Joints = Joints {
    command: "joint.tenon",
    between: &[],
    turned: Text::new(
        "The tenon belongs on the post and the mortise in the other timber, so name the post first.",
        "Der Zapfen gehört an den Pfosten und das Loch in das andere Holz. Nenne also den Pfosten zuerst.",
    ),
    at_once: None,
    fewer: [
        Text::new(
            "There is 1 tenon, this frame needs {want}.",
            "Es ist 1 Zapfen, dieser Rahmen braucht {want}.",
        ),
        Text::new(
            "There are {is} tenons, this frame needs {want}.",
            "Es sind {is} Zapfen, dieser Rahmen braucht {want}.",
        ),
    ],
    more: None,
};
