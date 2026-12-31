//! What a processing means where the file leaves a value out: the defaults of the schema (BTLx 2.1, the same in 2.0 to 2.4
//! but for one). They count for an empty element and for one that is not there; `docs/specs/btlx.md`, section 9.

use super::tree::Tag;

type Values = &'static [(&'static str, &'static str)];

/// The values that the reader asks for. One that is not in here has no default, and without it the processing is not read.
const DEFAULTS: &[(&str, Values)] = &[
    (
        "JackRafterCut",
        &[
            ("StartX", "0"),
            ("StartY", "0"),
            ("StartDepth", "0"),
            ("Angle", "90"),
            ("Inclination", "90"),
        ],
    ),
    (
        "LongitudinalCut",
        &[
            ("StartX", "0"),
            ("StartY", "20"),
            ("Inclination", "45"),
            ("StartLimited", "no"),
            ("EndLimited", "no"),
            ("Length", "0"),
            ("DepthLimited", "no"),
            ("AngleStart", "90"),
            ("AngleEnd", "90"),
        ],
    ),
    (
        "DoubleCut",
        &[
            ("StartX", "0"),
            ("StartY", "50"),
            ("Angle1", "45"),
            ("Inclination1", "90"),
            ("Angle2", "90"),
            ("Inclination2", "90"),
        ],
    ),
    (
        "Drilling",
        &[
            ("StartX", "0"),
            ("StartY", "0"),
            ("Angle", "0"),
            ("Inclination", "90"),
            ("DepthLimited", "yes"),
            ("Depth", "50"),
            ("Diameter", "20"),
        ],
    ),
    (
        "Lap",
        &[
            ("StartX", "0"),
            ("StartY", "0"),
            ("Angle", "90"),
            ("Inclination", "90"),
            ("Slope", "0"),
            ("Length", "100"),
            ("Width", "50"),
            ("Depth", "40"),
            ("LeadAngleParallel", "yes"),
            ("LeadInclinationParallel", "yes"),
        ],
    ),
    (
        "Mortise",
        &[
            ("StartX", "0"),
            ("StartY", "50"),
            ("StartDepth", "0"),
            ("Angle", "0"),
            ("Inclination", "90"),
            ("Slope", "90"),
            ("LengthLimitedTop", "yes"),
            ("LengthLimitedBottom", "yes"),
            ("Length", "80"),
            ("Width", "40"),
            ("Depth", "40"),
            ("Shape", "automatic"),
            ("ShapeRadius", "20"),
        ],
    ),
    (
        "Tenon",
        &[
            ("StartX", "0"),
            ("StartY", "50"),
            ("StartDepth", "50"),
            ("Angle", "90"),
            ("Inclination", "90"),
            ("Rotation", "90"),
            ("LengthLimitedTop", "yes"),
            ("LengthLimitedBottom", "yes"),
            ("Length", "80"),
            ("Width", "40"),
            ("Height", "40"),
            ("Shape", "automatic"),
            ("ShapeRadius", "20"),
            ("Chamfer", "no"),
        ],
    ),
    (
        "BirdsMouth",
        &[
            ("StartX", "0"),
            ("StartY", "0"),
            ("StartDepth", "20"),
            ("Angle", "90"),
            ("Inclination1", "45"),
            ("Inclination2", "135"),
            ("Depth", "20"),
            ("Width", "0"),
            ("WidthCounterPartLimited", "no"),
            ("WidthCounterPart", "120"),
            ("HeightCounterPartLimited", "no"),
            ("FaceLimitedFront", "no"),
            ("FaceLimitedBack", "no"),
            ("LeadAngleParallel", "yes"),
            ("LeadInclinationParallel", "yes"),
            ("RafterNailHole", "no"),
        ],
    ),
    (
        "Pocket",
        &[
            ("StartX", "0"),
            ("StartY", "0"),
            ("StartDepth", "0"),
            ("Angle", "0"),
            ("Inclination", "0"),
            ("Slope", "0"),
            ("Length", "200"),
            ("Width", "50"),
            ("InternalAngle", "90"),
            ("TiltRefSide", "90"),
            ("TiltEndSide", "90"),
            ("TiltOppSide", "90"),
            ("TiltStartSide", "90"),
        ],
    ),
    (
        "SimpleScarf",
        &[
            ("StartX", "0"),
            ("Length", "200"),
            ("DepthRefSide", "20"),
            ("DepthOppSide", "20"),
            ("NumDrillHole", "0"),
        ],
    ),
    (
        "StepJointNotch",
        &[
            ("StartX", "0"),
            ("StartY", "0"),
            ("NotchLimited", "no"),
            ("NotchWidth", "20"),
            ("StepDepth", "20"),
            ("HeelDepth", "20"),
            ("StrutHeight", "200"),
            ("StepShape", "double"),
            ("Mortise", "no"),
        ],
    ),
    (
        LIMITS,
        &[
            ("FaceLimitedStart", "yes"),
            ("FaceLimitedEnd", "yes"),
            ("FaceLimitedFront", "yes"),
            ("FaceLimitedBack", "yes"),
            ("FaceLimitedTop", "no"),
            ("FaceLimitedBottom", "yes"),
        ],
    ),
];

/// The attributes of this element in a `Lap` or a `Pocket`.
const LIMITS: &str = "MachiningLimits";

/// Empty if there is none. `is_2_0`: whether the file is of version 2.0, where a hole without a word about its depth goes
/// through; with `None` nobody knows, and this value has no default.
fn default(kind: &str, name: &str, is_2_0: Option<bool>) -> &'static str {
    if (kind, name) == ("Drilling", "DepthLimited") && is_2_0 != Some(false) {
        return is_2_0.map_or("", |_| "no");
    }
    let values = DEFAULTS.iter().find(|(own, _)| *own == kind);
    let value = values.and_then(|(_, values)| values.iter().find(|(own, _)| *own == name));
    value.map_or("", |(_, value)| value)
}

/// What the file says of a value of a processing, or else its default; empty if there is neither.
pub(super) fn value<'a>(processing: &'a Tag, name: &str, is_2_0: Option<bool>) -> &'a str {
    match processing.word(name) {
        "" => default(&processing.name, name, is_2_0),
        text => text,
    }
}

/// The same for the limits of a `Lap` or a `Pocket`.
pub(super) fn limit<'a>(processing: &'a Tag, name: &str) -> &'a str {
    match processing.kid(LIMITS).map_or("", |own| own.attr(name)) {
        "" => default(LIMITS, name, None),
        text => text,
    }
}
