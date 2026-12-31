//! Names of buildings and storeys. The database holds them inside a small IFC text; its elements
//! refer to the entries of that text by their global id.

use std::collections::HashMap;

/// How far to look for the end of a name. Without it, a text full of names that never end would take
/// a time that grows with the square of its length.
const MAX_ENTRY: usize = 4096;

/// Global id (22 letters) to name, for every building and storey in the text.
pub fn names(ifc: &str) -> HashMap<String, String> {
    let mut names = HashMap::new();
    for entity in ["IFCBUILDING(", "IFCBUILDINGSTOREY("] {
        for (at, _) in ifc.match_indices(entity) {
            // IFCBUILDINGSTOREY('<global id>',<owner>,'<name>',...
            let start = at + entity.len();
            let end = ifc.floor_char_boundary(start + MAX_ENTRY);
            let found = ifc.get(start..end).and_then(|rest| {
                let (guid, rest) = rest.strip_prefix('\'')?.split_once('\'')?;
                let (_owner, rest) = rest.strip_prefix(',')?.split_once(',')?;
                Some((guid, string(rest)?))
            });
            if let Some((guid, name)) = found {
                names.insert(guid.to_owned(), name);
            }
        }
    }
    names
}

/// The Part 21 string at the start of `text`.
fn string(text: &str) -> Option<String> {
    let mut rest = text.trim_start().strip_prefix('\'')?;
    let mut out = String::new();
    loop {
        if let Some(tail) = rest.strip_prefix("''") {
            out.push('\'');
            rest = tail;
        } else if rest.starts_with('\'') {
            return Some(out);
        } else if let Some(tail) = rest.strip_prefix("\\X2\\") {
            let (code, tail) = tail.split_once("\\X0\\")?;
            let units: Option<Vec<u16>> = code
                .as_bytes()
                .chunks(4)
                .map(|hex| u16::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok())
                .collect();
            out.push_str(&String::from_utf16_lossy(&units?));
            rest = tail;
        } else if let Some(tail) = rest.strip_prefix("\\X\\") {
            let (code, tail) = tail.split_at_checked(2)?;
            out.push(char::from(u8::from_str_radix(code, 16).ok()?));
            rest = tail;
        } else {
            let mut letters = rest.chars();
            out.push(letters.next()?);
            rest = letters.as_str();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_names_with_escapes_and_survives_broken_text() {
        // U+00FC is "ü", U+2014 is a dash; '' stands for one quote mark.
        let ifc = "#8=IFCBUILDING('0000000000000000000001',#7,'Haus ''A''',$);\n\
                   #9= IFCBUILDINGSTOREY('0000000000000000000002',#7,'T\\X2\\00FC\\X0\\r \
                   \\X2\\2014\\X0\\ \\X\\FC',$,$);\n\
                   #10=IFCBUILDINGSTOREY('0000000000000000000003',#7,$,$,$);\n\
                   #11=IFCBUILDINGSTOREY('0000000000000000000004',#7,'open \\X2\\00";
        let names = names(ifc);
        assert_eq!(names.len(), 2);
        assert_eq!(names["0000000000000000000001"], "Haus 'A'");
        assert_eq!(names["0000000000000000000002"], "Tür — ü");
    }
}
