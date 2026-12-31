//! The order of rows in the lists.

use std::{cmp::Ordering, iter::Peekable, str::Chars};

use frato_command::{Cell, ElementKind, ElementView};

/// Compares two elements by one column of the element list.
pub(crate) fn compare_elements(a: &ElementView, b: &ElementView, key: &str) -> Ordering {
    let kind = |element: &ElementView| match element.kind {
        ElementKind::Beam => 0,
        ElementKind::RoundBeam => 1,
        ElementKind::SteelBeam => 2,
        ElementKind::Panel => 3,
        ElementKind::Body => 4,
    };
    let numbers = |a: Option<u32>, b: Option<u32>| a.is_none().cmp(&b.is_none()).then(a.cmp(&b));
    match key {
        "part" => numbers(a.part_number, b.part_number),
        "order" => numbers(a.order_number, b.order_number),
        "kind" => kind(a).cmp(&kind(b)),
        "name" => compare_texts(&a.name, &b.name),
        "group" => compare_texts(&a.group, &b.group),
        "subgroup" => compare_texts(&a.subgroup, &b.subgroup),
        "storey" => compare_texts(&a.storey, &b.storey),
        "material" => compare_texts(&a.material, &b.material),
        "colour" => compare_texts(&a.colour, &b.colour),
        "comment" => compare_texts(&a.comment, &b.comment),
        "length" => finished_length(a).total_cmp(&finished_length(b)),
        "drawn" => a.length.total_cmp(&b.length),
        "width" => a.width.total_cmp(&b.width),
        "height" => a.height.total_cmp(&b.height),
        "visible" => b.visible.cmp(&a.visible),
        _ => a.id.cmp(&b.id),
    }
}

/// The length of the finished part, as every list has it. The drawn one, as long as the other is being worked out.
pub(crate) fn finished_length(element: &ElementView) -> f64 {
    element.cut_length.unwrap_or(element.length)
}

pub(crate) fn compare_cells(a: &Cell, b: &Cell) -> Ordering {
    let number = |cell: &Cell| match cell {
        // Counts are far below the point where this loses digits.
        #[expect(clippy::cast_precision_loss)]
        Cell::Integer(value) => Some(*value as f64),
        Cell::Number { value, .. } => Some(*value),
        Cell::Empty | Cell::Text(_) => None,
    };
    // Numbers, then texts, then what is empty, as in the written list.
    let kind = |cell: &Cell| match cell {
        Cell::Integer(_) | Cell::Number { .. } => 0,
        Cell::Text(_) => 1,
        Cell::Empty => 2,
    };
    match (a, b) {
        (Cell::Text(a), Cell::Text(b)) => compare_texts(a, b),
        _ => match (number(a), number(b)) {
            (Some(a), Some(b)) => a.total_cmp(&b),
            _ => kind(a).cmp(&kind(b)),
        },
    }
}

/// The way people sort: `Sparren 2` before `Sparren 10`, `Ä` beside `A`, empty texts last.
pub(crate) fn compare_texts(a: &str, b: &str) -> Ordering {
    let empty_last = a.is_empty().cmp(&b.is_empty());
    if empty_last != Ordering::Equal {
        return empty_last;
    }
    let (mut left, mut right) = (a.chars().peekable(), b.chars().peekable());
    loop {
        let order = match (left.peek().copied(), right.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, Some(_)) => Ordering::Less,
            (Some(_), None) => Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                compare_numbers(&mut left, &mut right)
            }
            (Some(x), Some(y)) => {
                left.next();
                right.next();
                base_letter(x).cmp(&base_letter(y))
            }
        };
        if order != Ordering::Equal {
            return order;
        }
    }
}

fn base_letter(letter: char) -> char {
    match letter.to_lowercase().next().unwrap_or(letter) {
        'ä' => 'a',
        'ö' => 'o',
        'ü' => 'u',
        'ß' => 's',
        other => other,
    }
}

/// Compares two runs of digits by value, however long they are.
fn compare_numbers(a: &mut Peekable<Chars<'_>>, b: &mut Peekable<Chars<'_>>) -> Ordering {
    let digits = |chars: &mut Peekable<Chars<'_>>| -> String {
        std::iter::from_fn(|| chars.next_if(char::is_ascii_digit)).collect()
    };
    let (a, b) = (digits(a), digits(b));
    let (a, b) = (a.trim_start_matches('0'), b.trim_start_matches('0'));
    a.len().cmp(&b.len()).then_with(|| a.cmp(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_sort_the_way_people_expect() {
        let text = |text: &str| Cell::Text(text.to_owned());
        let number = |value| Cell::Number { value, decimals: 1 };
        for expected in [
            // Numbers in names by value, umlauts beside their letter, nothing at the end.
            vec![
                text("äste"),
                text("Balken"),
                text("Sparren 2"),
                text("Sparren 10"),
                text(""),
            ],
            vec![number(2.5), Cell::Integer(10), number(100.0), Cell::Empty],
        ] {
            let mut cells: Vec<Cell> = expected.iter().rev().cloned().collect();
            cells.sort_by(compare_cells);
            assert_eq!(cells, expected);
        }
    }
}
