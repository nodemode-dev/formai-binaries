use crate::{limits, Error, Result};

fn hidden(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '\u{00ad}' | '\u{061c}' | '\u{180e}' | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e007f}')
}

/// A name the other side gave, fit to be shown: no control or direction
/// characters, one line, at most [`limits::NAME_CHARS`].
pub fn clean_label(text: &str) -> String {
    let shown: String = text.chars().filter(|c| !hidden(*c)).collect();
    let joined = shown.split_whitespace().collect::<Vec<_>>().join(" ");
    joined.chars().take(limits::NAME_CHARS).collect()
}

/// Checks a file name the other side offered. It must be a bare name that every
/// platform reads as one name inside one folder; anything else is refused, not
/// repaired.
pub fn clean_file_name(name: &str) -> Result<&str> {
    let refuse = |why: &str| Err(Error::malformed(format!("a file name {why}")));
    if name.is_empty() || name.len() > limits::FILE_NAME_BYTES {
        return refuse("is empty or too long");
    }
    if name.chars().any(|c| hidden(c) || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')) {
        return refuse("holds a character that is not allowed");
    }
    if name.starts_with(['.', ' ']) || name.ends_with(['.', ' ']) {
        return refuse("starts or ends with a dot or a space");
    }
    let stem = name.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    let numbered = |prefix: &str| {
        stem.strip_prefix(prefix).is_some_and(|rest| {
            let mut rest = rest.chars();
            matches!((rest.next(), rest.next()), (Some('0'..='9' | '\u{b9}' | '\u{b2}' | '\u{b3}'), None))
        })
    };
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$") || numbered("COM") || numbered("LPT") {
        return refuse("is a device name on Windows");
    }
    Ok(name)
}
