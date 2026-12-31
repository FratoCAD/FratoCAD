//! A very small XML writer: elements with attributes and either text or children.

/// One element. The text and the children never occur together in BTLx.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Node {
    name: &'static str,
    attrs: Vec<(&'static str, String)>,
    text: Option<String>,
    kids: Vec<Node>,
}

impl Node {
    pub fn new(name: &'static str) -> Self {
        Self {
            name,
            attrs: Vec::new(),
            text: None,
            kids: Vec::new(),
        }
    }

    pub fn is(&self, name: &str) -> bool {
        self.name == name
    }

    pub fn attr(mut self, key: &'static str, value: impl Into<String>) -> Self {
        self.attrs.push((key, value.into()));
        self
    }

    pub fn text(mut self, value: impl Into<String>) -> Self {
        self.text = Some(value.into());
        self
    }

    pub fn kid(mut self, node: Node) -> Self {
        self.kids.push(node);
        self
    }

    pub fn kids(mut self, nodes: impl IntoIterator<Item = Node>) -> Self {
        self.kids.extend(nodes);
        self
    }

    pub fn push(&mut self, node: Node) {
        self.kids.push(node);
    }

    /// Writes the element and everything below it, two spaces per level.
    pub fn render(&self, out: &mut String, depth: usize) {
        indent(out, depth);
        out.push('<');
        out.push_str(self.name);
        for (key, value) in &self.attrs {
            out.push(' ');
            out.push_str(key);
            out.push_str("=\"");
            escape_into(out, value, true);
            out.push('"');
        }
        match (&self.text, self.kids.is_empty()) {
            (Some(text), _) => {
                out.push('>');
                escape_into(out, text, false);
                out.push_str("</");
                out.push_str(self.name);
                out.push_str(">\n");
            }
            (None, true) => out.push_str("/>\n"),
            (None, false) => {
                out.push_str(">\n");
                for kid in &self.kids {
                    kid.render(out, depth + 1);
                }
                indent(out, depth);
                out.push_str("</");
                out.push_str(self.name);
                out.push_str(">\n");
            }
        }
    }
}

fn indent(out: &mut String, depth: usize) {
    for _ in 0..depth {
        out.push_str("  ");
    }
}

/// XML 1.0 allows tab, line feed, carriage return and the characters from U+0020, except the two
/// non-characters at the end of the plane. Anything else would make the file unreadable, so it
/// becomes a space.
fn allowed(ch: char) -> bool {
    matches!(ch, '\t' | '\n' | '\r' | ' '..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}')
        || u32::from(ch) >= 0x1_0000
}

fn escape_into(out: &mut String, text: &str, attribute: bool) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attribute => out.push_str("&quot;"),
            '\'' if attribute => out.push_str("&apos;"),
            '\t' if attribute => out.push_str("&#9;"),
            '\n' if attribute => out.push_str("&#10;"),
            '\r' if attribute => out.push_str("&#13;"),
            c if allowed(c) => out.push(c),
            _ => out.push(' '),
        }
    }
}

/// A number the way BTLx wants it: plain decimals, at most six after the point, no `-0`.
pub(crate) fn num(value: f64) -> String {
    let rounded = (value * 1e6).round() / 1e6;
    let rounded = if rounded == 0.0 { 0.0 } else { rounded };
    format!("{rounded}")
}

/// A direction: nine decimals, so that long parts do not drift.
pub(crate) fn fine(value: f64) -> String {
    let rounded = (value * 1e9).round() / 1e9;
    let rounded = if rounded == 0.0 { 0.0 } else { rounded };
    format!("{rounded}")
}

pub(crate) fn yes_no(flag: bool) -> &'static str {
    if flag { "yes" } else { "no" }
}
