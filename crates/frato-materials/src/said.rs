//! What the name of a material says about its values: `Mineralwolle 035`, `Dampfbremse sd 10`.

/// The thermal conductivities in a name in small letters: the group, `035` or `wlg035`, or the value, `0,035`.
pub(crate) fn lambdas(name: &str) -> impl Iterator<Item = f64> {
    /// What stands for more is a thickness in a name, no insulation has it.
    const MOST: f64 = 0.2;
    let name = name.replace(',', ".");
    let words = name.split(|c: char| !c.is_ascii_digit() && c != '.');
    let of = |word: &str| {
        let word = word.trim_matches('.');
        let value: f64 = word.parse().ok()?;
        let is_group = word.len() == 3 && word.starts_with('0') && !word.contains('.');
        let value = if is_group { value / 1000.0 } else { value };
        (value > 0.0 && value < MOST).then_some(value)
    };
    words.filter_map(of).collect::<Vec<_>>().into_iter()
}

/// The number behind one of these words in a name in small letters: `sd 10`, `sd=0,5`, `sd-wert > 1500`.
pub(crate) fn after(name: &str, words: &[&str]) -> Option<f64> {
    let number = |word: &str| {
        name.match_indices(word).find_map(|(at, _)| {
            let (before, rest) = (name.get(..at)?, name.get(at + word.len()..)?);
            if before
                .chars()
                .next_back()
                .is_some_and(char::is_alphanumeric)
            {
                return None;
            }
            let rest = rest.trim_start_matches("-wert");
            let rest = rest.trim_start_matches([' ', '=', ':', '>', '≥', '<', '~']);
            let end = rest.find(|c: char| !c.is_ascii_digit() && !matches!(c, '.' | ','));
            let digits = rest.get(..end.unwrap_or(rest.len()))?;
            let digits = digits.trim_matches(['.', ',']).replace(',', ".");
            digits.parse::<f64>().ok()
        })
    };
    words.iter().copied().find_map(number)
}
