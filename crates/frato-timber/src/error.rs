use frato_geom::GeomError;

use crate::element::ElementId;
use crate::joint::JointId;
use crate::part::IssueKind;

/// Why an operation on the model was refused. The model is unchanged afterwards.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ModelError {
    #[error("element {0} does not exist")]
    UnknownElement(ElementId),
    #[error("joint {0} does not exist")]
    UnknownJoint(JointId),
    #[error(transparent)]
    Geometry(#[from] GeomError),
    #[error("{0} is outside the allowed range")]
    OutOfRange(&'static str),
    /// A number outside its limits. `low_open`: the lower limit itself is not allowed either.
    #[error("{name} is {value}, outside the allowed range {low} to {high}")]
    Limits {
        name: &'static str,
        value: f64,
        low: f64,
        high: f64,
        low_open: bool,
    },
    /// A timber would have to get shorter by more than it is long, because what it is joined to moves.
    #[error(
        "nothing would be left of {id}: it is {length:.1} long and would have to get {by:.1} shorter; go less far, or choose it as well"
    )]
    NothingLeft { id: ElementId, length: f64, by: f64 },
    #[error("{0}")]
    Invalid(&'static str),
    /// So many parts and joints that one command would make.
    #[error("that would make {made} new parts and joints; one command makes at most {most}")]
    TooManyNew { made: usize, most: usize },
    #[error("the id counter is exhausted")]
    IdsExhausted,
    #[error("a saved model is inconsistent: {0}")]
    Inconsistent(&'static str),
    #[error(transparent)]
    Unfit(IssueKind),
}

pub type Result<T> = std::result::Result<T, ModelError>;

/// A number that lies outside `low..=high` (or above `low`, when `low_open`).
pub(crate) fn limits(
    name: &'static str,
    value: f64,
    (low, high): (f64, f64),
    low_open: bool,
) -> ModelError {
    ModelError::Limits {
        name,
        value,
        low,
        high,
        low_open,
    }
}

/// Checks that `value` is finite and not larger than `limit` in magnitude.
pub(crate) fn bounded(value: f64, limit: f64, name: &'static str) -> Result<f64> {
    if value.is_finite() && value.abs() <= limit {
        Ok(value)
    } else {
        Err(ModelError::Limits {
            name,
            value,
            low: -limit,
            high: limit,
            low_open: false,
        })
    }
}

/// Checks that `value` lies in `(0, limit]`.
pub(crate) fn positive_bounded(value: f64, limit: f64, name: &'static str) -> Result<f64> {
    if value.is_finite() && value > 0.0 && value <= limit {
        Ok(value)
    } else {
        Err(ModelError::Limits {
            name,
            value,
            low: 0.0,
            high: limit,
            low_open: true,
        })
    }
}
