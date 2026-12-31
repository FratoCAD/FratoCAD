//! Text content: `%%d` style codes of single line texts and the formatting codes of MTEXT.

use crate::encoding::unescape_unicode;

/// `%%d` degree, `%%p` plus-minus, `%%c` diameter, `%%%` percent, `%%nnn` a character by number;
/// `%%u`, `%%o` and `%%k` (underline and the like) are dropped.
pub(crate) fn clean_plain(s: &str) -> String {
    let s = unescape_unicode(s);
    if !s.contains("%%") {
        return s;
    }
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        if c == '%' && chars.get(i + 1) == Some(&'%') {
            match chars.get(i + 2).map(|c| c.to_ascii_lowercase()) {
                Some('d') => out.push('°'),
                Some('p') => out.push('±'),
                Some('c') => out.push('Ø'),
                Some('%') => out.push('%'),
                Some('u' | 'o' | 'k') => {}
                Some(d) if d.is_ascii_digit() => {
                    let digits: String = chars.iter().skip(i + 2).take(3).collect();
                    if let Ok(n) = digits.parse::<u32>()
                        && digits.len() == 3
                        && let Some(ch) = char::from_u32(n)
                    {
                        out.push(ch);
                        i += 5;
                        continue;
                    }
                    out.push(c);
                    i += 1;
                    continue;
                }
                _ => {
                    out.push(c);
                    i += 1;
                    continue;
                }
            }
            i += 3;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// The visible text of an MTEXT: paragraph ends become `\n`, fonts, colours, heights, stacked
/// fractions (`1/2`) and the braces are resolved.
pub(crate) fn clean_mtext(raw: &str) -> String {
    let s = unescape_unicode(raw);
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        match c {
            '{' | '}' => i += 1,
            '\\' => {
                let Some(&code) = chars.get(i + 1) else {
                    break;
                };
                i += 2;
                match code {
                    'P' | 'X' => out.push('\n'),
                    '~' => out.push(' '),
                    '\\' | '{' | '}' => out.push(code),
                    'L' | 'l' | 'O' | 'o' | 'K' | 'k' | 'N' => {}
                    'S' => {
                        let mut frac = String::new();
                        while let Some(&f) = chars.get(i) {
                            i += 1;
                            if f == ';' {
                                break;
                            }
                            frac.push(if f == '^' || f == '#' { '/' } else { f });
                        }
                        out.push_str(&frac);
                    }
                    // Codes with a value up to the semicolon: font, height, colour, width, ...
                    'f' | 'F' | 'H' | 'h' | 'C' | 'c' | 'T' | 't' | 'Q' | 'q' | 'W' | 'w' | 'A'
                    | 'a' | 'p' | 'M' => {
                        while let Some(&f) = chars.get(i) {
                            i += 1;
                            if f == ';' {
                                break;
                            }
                        }
                    }
                    other => out.push(other),
                }
            }
            _ => {
                out.push(c);
                i += 1;
            }
        }
    }
    clean_plain(&out)
}
