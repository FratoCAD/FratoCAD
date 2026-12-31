//! A column that is worked out from others, such as `weight / running_metres`: numbers and fields with the four kinds of
//! sums and brackets. What it adds up to in a row of several parts follows from the formula, see [`Formula::adds_up`].

use crate::layout::{ColumnField, FieldKind};

/// Longest formula, in characters. It is read by going down into its brackets, so it must not be endless.
const LONGEST: usize = 199;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sign {
    Plus,
    Minus,
    Times,
    By,
}

impl Sign {
    const fn text(self) -> &'static str {
        match self {
            Self::Plus => "+",
            Self::Minus => "-",
            Self::Times => "*",
            Self::By => "/",
        }
    }

    const fn is_dot(self) -> bool {
        matches!(self, Self::Times | Self::By)
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Node {
    /// At least zero, and never beyond what a number can hold.
    Number(f64),
    Field(Box<ColumnField>),
    Less(Box<Node>),
    Two(Sign, Box<Node>, Box<Node>),
}

// Its numbers are none that differ from themselves.
impl Eq for Node {}

/// What becomes of a formula when the parts of a row are put together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Growth {
    /// The same for each of them.
    Stays,
    /// It is the sum of theirs.
    Adds,
    /// It has to be worked out again, as a weight by the metre.
    Neither,
}

/// A sum of fields, each in its usual unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Formula(Node);

impl Formula {
    /// Reads a formula. `name` says which field is meant by a word; the longest one that it knows counts, as a heading
    /// may have a stroke in it. A word in square brackets is a field whatever is in it. The error is the
    /// part that could not be read.
    pub fn read(
        text: &str,
        name: &dyn Fn(&str) -> Option<ColumnField>,
    ) -> std::result::Result<Self, String> {
        if text.chars().count() > LONGEST {
            return Err(text.chars().take(LONGEST).collect());
        }
        let mut reader = Reader { rest: text, name };
        let node = reader.sum()?;
        reader.skip();
        if !reader.rest.is_empty() {
            return Err(reader.rest.to_owned());
        }
        let formula = Self(node);
        // It is kept as text, and what it says there must be the same.
        let same = |word: &str| Some(ColumnField::from_key(word));
        let key = formula.key();
        let is_kept = key == text
            || key.chars().count() <= LONGEST && Self::read(&key, &same).as_ref() == Ok(&formula);
        is_kept.then_some(formula).ok_or_else(|| text.to_owned())
    }

    /// As files have it.
    pub(crate) fn key(&self) -> String {
        let name = |field: &ColumnField| match field {
            ColumnField::Attribute(_) => format!("[{}]", field.key()),
            field => field.key(),
        };
        self.text(&name, "", '.')
    }

    /// The formula with these names for its fields, for people with spaces about its signs.
    pub fn text(&self, name: &dyn Fn(&ColumnField) -> String, gap: &str, point: char) -> String {
        let mut out = String::new();
        self.0.write(
            &mut out,
            &|node| match node {
                Node::Number(number) => number.to_string().replace('.', &point.to_string()),
                Node::Field(field) => name(field),
                _ => String::new(),
            },
            gap,
        );
        out
    }

    /// The fields that it is made of.
    pub fn fields(&self) -> Vec<&ColumnField> {
        let mut all = Vec::new();
        self.0.fields(&mut all);
        all
    }

    /// Whether the sum of several rows is that of the formula, as for a number of pieces times a price. A weight by the metre
    /// has none.
    pub fn adds_up(&self) -> bool {
        self.0.growth() == Growth::Adds
    }

    /// The result, with the value of each field in its usual unit. `None` if one is missing or something is divided by nothing.
    pub(crate) fn result(&self, value: &dyn Fn(&ColumnField) -> Option<f64>) -> Option<f64> {
        self.0.result(value).filter(|result| result.is_finite())
    }
}

impl Node {
    fn write(&self, out: &mut String, leaf: &dyn Fn(&Self) -> String, gap: &str) {
        let part = |out: &mut String, node: &Self, is_in: bool| {
            if is_in {
                out.push('(');
            }
            node.write(out, leaf, gap);
            if is_in {
                out.push(')');
            }
        };
        match self {
            Self::Number(_) | Self::Field(_) => out.push_str(&leaf(self)),
            Self::Less(node) => {
                out.push('-');
                part(out, node, matches!(**node, Self::Two(..)));
            }
            Self::Two(sign, first, second) => {
                let is_line = |node: &Self| matches!(node, Self::Two(own, ..) if !own.is_dot());
                part(out, first, sign.is_dot() && is_line(first));
                out.push_str(gap);
                out.push_str(sign.text());
                out.push_str(gap);
                let is_two = matches!(**second, Self::Two(..));
                part(out, second, is_two && (sign.is_dot() || is_line(second)));
            }
        }
    }

    fn fields<'a>(&'a self, all: &mut Vec<&'a ColumnField>) {
        match self {
            Self::Number(_) => {}
            Self::Field(field) => all.push(field),
            Self::Less(node) => node.fields(all),
            Self::Two(_, first, second) => {
                first.fields(all);
                second.fields(all);
            }
        }
    }

    fn growth(&self) -> Growth {
        match self {
            Self::Number(_) => Growth::Stays,
            Self::Field(field) if field.sums() => Growth::Adds,
            Self::Field(_) => Growth::Stays,
            Self::Less(node) => node.growth(),
            Self::Two(sign, first, second) => match (sign, first.growth(), second.growth()) {
                (_, Growth::Stays, Growth::Stays) => Growth::Stays,
                (Sign::Plus | Sign::Minus, Growth::Adds, Growth::Adds)
                | (Sign::Times | Sign::By, Growth::Adds, Growth::Stays)
                | (Sign::Times, Growth::Stays, Growth::Adds) => Growth::Adds,
                _ => Growth::Neither,
            },
        }
    }

    fn result(&self, value: &dyn Fn(&ColumnField) -> Option<f64>) -> Option<f64> {
        Some(match self {
            Self::Number(number) => *number,
            Self::Field(field) => value(field)?,
            Self::Less(node) => -node.result(value)?,
            Self::Two(sign, first, second) => {
                let (first, second) = (first.result(value)?, second.result(value)?);
                match sign {
                    Sign::Plus => first + second,
                    Sign::Minus => first - second,
                    Sign::Times => first * second,
                    Sign::By if second == 0.0 => return None,
                    Sign::By => first / second,
                }
            }
        })
    }
}

struct Reader<'a> {
    rest: &'a str,
    name: &'a dyn Fn(&str) -> Option<ColumnField>,
}

impl Reader<'_> {
    fn skip(&mut self) {
        self.rest = self.rest.trim_start();
    }

    fn sign(&mut self, is_dot: bool) -> Option<Sign> {
        self.skip();
        let sign = match self.rest.chars().next()? {
            '+' => Sign::Plus,
            '-' | '−' => Sign::Minus,
            '*' | '×' | '·' => Sign::Times,
            '/' | '÷' => Sign::By,
            _ => return None,
        };
        (sign.is_dot() == is_dot).then(|| {
            self.advance(1);
            sign
        })
    }

    /// Goes on by so many characters.
    fn advance(&mut self, count: usize) {
        let at = self.rest.char_indices().nth(count).map(|(at, _)| at);
        self.rest = at.and_then(|at| self.rest.get(at..)).unwrap_or_default();
    }

    fn stuck<T>(&self) -> std::result::Result<T, String> {
        Err(self.rest.to_owned())
    }

    fn sum(&mut self) -> std::result::Result<Node, String> {
        let mut node = self.product()?;
        while let Some(sign) = self.sign(false) {
            node = Node::Two(sign, Box::new(node), Box::new(self.product()?));
        }
        Ok(node)
    }

    fn product(&mut self) -> std::result::Result<Node, String> {
        let mut node = self.part()?;
        while let Some(sign) = self.sign(true) {
            node = Node::Two(sign, Box::new(node), Box::new(self.part()?));
        }
        Ok(node)
    }

    fn part(&mut self) -> std::result::Result<Node, String> {
        self.skip();
        match self.rest.chars().next() {
            Some('-' | '−') => {
                self.advance(1);
                Ok(Node::Less(Box::new(self.part()?)))
            }
            Some('(') => {
                self.advance(1);
                let node = self.sum()?;
                self.skip();
                if !self.rest.starts_with(')') {
                    return self.stuck();
                }
                self.advance(1);
                Ok(node)
            }
            Some('[') => {
                let word = self.rest.get(1..).and_then(|rest| rest.split_once(']'));
                let Some((word, rest)) = word else {
                    return self.stuck();
                };
                let Some(field) = self.field(word) else {
                    return self.stuck();
                };
                self.rest = rest;
                Ok(field)
            }
            Some(first) if first.is_ascii_digit() => {
                let is_part = |c: char| c.is_ascii_digit() || matches!(c, '.' | ',');
                let end = self.rest.find(|c| !is_part(c)).unwrap_or(self.rest.len());
                let (number, rest) = self.rest.split_at_checked(end).unwrap_or((self.rest, ""));
                let number = number.replace(',', ".").parse::<f64>().ok();
                let Some(number) = number.filter(|number| number.is_finite()) else {
                    return self.stuck();
                };
                self.rest = rest;
                Ok(Node::Number(number))
            }
            _ => self.word(),
        }
    }

    /// The longest word that is a field and ends before a sign or at the end.
    fn word(&mut self) -> std::result::Result<Node, String> {
        let is_end = |c: char| "+-−*×·/÷()[]".contains(c);
        let ends = self.rest.char_indices().filter(|(_, c)| is_end(*c));
        let mut ends: Vec<usize> = ends.map(|(at, _)| at).collect();
        ends.push(self.rest.len());
        for end in ends.into_iter().rev() {
            let Some((word, rest)) = self.rest.split_at_checked(end) else {
                continue;
            };
            if let Some(field) = self.field(word) {
                self.rest = rest;
                return Ok(field);
            }
        }
        self.stuck()
    }

    /// Texts that are no numbers, shares and other formulas cannot be counted with. An own field may hold a number.
    fn field(&self, word: &str) -> Option<Node> {
        let field = (self.name)(word.trim())?;
        let is_own = matches!(field, ColumnField::Attribute(_));
        let counts = !matches!(
            field.kind(),
            FieldKind::Text | FieldKind::Percent | FieldKind::Number
        );
        (is_own || counts).then(|| Node::Field(Box::new(field)))
    }
}
