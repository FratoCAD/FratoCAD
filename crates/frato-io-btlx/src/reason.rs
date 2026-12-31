//! Why something is left out of the file, in both languages.

use frato_command::Message;
use frato_timber::JointParams;

/// What stopped a cut or a joint from becoming a BTLx processing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Reason {
    AnglesOutOfRange,
    /// What it is, in English and in German.
    ValueOutOfRange(&'static str, &'static str),
    HoleInside,
    HoleMissesPart,
    /// The notch for a round timber whose axis lies beside the wood.
    RoundNotch,
    /// Closed on all sides, or with a mouth narrower than BTLx has it.
    Enclosed,
    Shape,
    Degenerate,
}

impl Reason {
    pub fn text(&self) -> Message {
        match self {
            Self::AnglesOutOfRange => Message::new(
                "The angles are outside what BTLx allows (0.1 to 179.9 degrees).",
                "Die Winkel liegen außerhalb dessen, was BTLx erlaubt (0,1 bis 179,9 Grad).",
            ),
            Self::ValueOutOfRange(en, de) => Message::new(
                format!("A value of {en} is outside what BTLx allows."),
                format!("Ein Wert bei {de} liegt außerhalb dessen, was BTLx erlaubt."),
            ),
            Self::HoleInside => Message::new(
                "The hole lies inside the part and comes out at no face.",
                "Die Bohrung liegt im Bauteil und kommt an keiner Fläche heraus.",
            ),
            Self::HoleMissesPart => Message::new(
                "The hole does not meet the part.",
                "Die Bohrung trifft das Bauteil nicht.",
            ),
            Self::RoundNotch => Message::new(
                "The notch is round, and BTLx has no processing for a hollow in the surface.",
                "Die Ausklinkung ist rund, und für eine Mulde in der Oberfläche gibt es in BTLx keine Bearbeitung.",
            ),
            Self::Enclosed => Message::new(
                "The cut does not open to a side of the part in a way that BTLx can describe.",
                "Der Schnitt öffnet sich zu keiner Seite des Bauteils so, wie BTLx es beschreiben kann.",
            ),
            Self::Shape => Message::new(
                "BTLx has no processing for the shape of this cut.",
                "Für die Form dieses Schnitts gibt es in BTLx keine Bearbeitung.",
            ),
            Self::Degenerate => {
                Message::new("The geometry is degenerate.", "Die Geometrie ist entartet.")
            }
        }
    }
}

/// The name of a joint kind in both languages: (English, German).
pub(crate) fn joint_name(params: &JointParams) -> (&'static str, &'static str) {
    match params {
        JointParams::EndCut(_) => ("end cut", "Stirnschnitt"),
        JointParams::Trim(_) => ("trim", "Anschnitt"),
        JointParams::Tenon(_) => ("tenon", "Zapfen"),
        JointParams::HalfLap(_) => ("half lap", "Überblattung"),
        JointParams::Birdsmouth(_) => ("birdsmouth", "Kerve"),
        JointParams::RidgeCut(_) => ("ridge cut", "Firstschnitt"),
        JointParams::Drilling(_) => ("drilling", "Bohrung"),
        JointParams::PlaneCut(_) => ("plane cut", "Ebenenschnitt"),
        JointParams::Notch(_) => ("notch", "Ausklinkung"),
        JointParams::Recess(_) => ("notch", "Aussparung"),
        JointParams::Head(_) => ("head", "Balkenkopf"),
        JointParams::EdgeProfile(_) => ("edge profile", "Kantenprofil"),
        JointParams::Step(_) => ("step joint", "Versatz"),
        JointParams::Dovetail(_) => ("dovetail", "Schwalbenschwanz"),
        JointParams::Splice(_) => ("splice", "Längsstoß"),
        JointParams::Bridle(_) => ("bridle joint", "Scherzapfen"),
        JointParams::Fastener(_) => ("fastener", "Verbindungsmittel"),
        JointParams::Hanger(_) => ("joist hanger", "Balkenschuh"),
        JointParams::Bracket(_) => ("angle bracket", "Winkelverbinder"),
    }
}
