use crate::xml::{Node, num, yes_no};

/// One BTLx processing before it gets its number.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Processing {
    pub kind: &'static str,
    /// The reference side the parameters refer to, 1 to 6.
    pub side: u8,
    marks: Vec<(&'static str, &'static str)>,
    params: Vec<Node>,
    /// What the schema has no place for.
    user: Vec<(&'static str, String)>,
    finite: bool,
}

/// A processing that makes a cut from one side of the part, and how far its floor or its main face
/// is from square to that side: 0 is square.
#[derive(Debug, Clone)]
pub(crate) struct Fit {
    pub off: f64,
    /// How deep the tool goes in, where another side would do as well.
    pub deep: f64,
    pub processing: Processing,
}

/// The side from which the cut stands closest to square; of equal ones the one with the least depth, then the lower
/// number.
pub(crate) fn best(
    sides: std::ops::RangeInclusive<u8>,
    make: impl Fn(u8) -> Option<Fit>,
) -> Option<Fit> {
    let mut found: Option<Fit> = None;
    for fit in sides.filter_map(make).filter(|f| f.processing.finite) {
        let is_better = |best: &Fit| {
            let is_alike = fit.off <= best.off + 1e-9;
            fit.off < best.off - 1e-9 || is_alike && fit.deep < best.deep - 1e-6
        };
        if found.as_ref().is_none_or(is_better) {
            found = Some(fit);
        }
    }
    found
}

impl Processing {
    pub fn new(kind: &'static str, side: u8) -> Self {
        Self {
            kind,
            side,
            marks: Vec::new(),
            params: Vec::new(),
            user: Vec::new(),
            finite: true,
        }
    }

    /// False if a number is not finite; such a processing is not written.
    pub fn is_finite(&self) -> bool {
        self.finite
    }

    /// An attribute of the processing itself.
    pub fn mark(mut self, name: &'static str, value: &'static str) -> Self {
        self.marks.push((name, value));
        self
    }

    pub fn number(mut self, name: &'static str, value: f64) -> Self {
        self.finite &= value.is_finite();
        self.params.push(Node::new(name).text(num(value)));
        self
    }

    pub fn word(mut self, name: &'static str, value: &str) -> Self {
        self.params.push(Node::new(name).text(value));
        self
    }

    /// What the edges of a tenon or a mortise look like; without a radius they are sharp.
    pub fn edges(mut self, radius: f64) -> Self {
        self.params.retain(|node| !node.is("Shape"));
        if radius > 0.0 {
            self.word("Shape", "radius").number("ShapeRadius", radius)
        } else {
            self.word("Shape", "square")
        }
    }

    pub fn flag(mut self, name: &'static str, value: bool) -> Self {
        self.params.push(Node::new(name).text(yes_no(value)));
        self
    }

    pub fn user(mut self, name: &'static str, value: String) -> Self {
        self.user.push((name, value));
        self
    }

    pub fn element(mut self, node: Node) -> Self {
        self.params.push(node);
        self
    }

    /// `joints` names the joints of the model it came from, so that a reader can map it back. The
    /// fasteners of a sheet come from none.
    pub fn into_node(self, process_id: u32, joints: Option<&str>) -> Node {
        let joints = joints.map(|joints| ("FratoCAD.Joint", joints.to_owned()));
        let user = joints.into_iter().chain(self.user).map(|(name, value)| {
            Node::new("UserAttribute")
                .attr("Name", name)
                .attr("Value", value)
                .attr("Type", "string")
        });
        let marks = self.marks.into_iter();
        marks
            .fold(Node::new(self.kind), |node, (name, value)| {
                node.attr(name, value)
            })
            .attr("Name", self.kind)
            .attr("Process", "yes")
            .attr("ProcessID", process_id.to_string())
            .attr("ReferencePlaneID", self.side.to_string())
            .kid(Node::new("UserAttributes").kids(user))
            .kids(self.params)
    }
}
