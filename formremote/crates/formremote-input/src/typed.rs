use formremote_proto::KeyCode;

/// A platform's number for a key by its place.
pub fn number(table: &[(&str, u16)], key: KeyCode) -> Option<u16> {
    table.iter().find(|(name, _)| *name == key.name()).map(|(_, number)| *number)
}

/// Whole notches out of what has added up; the rest stays for the next turn.
pub fn whole(kept: &mut f64, by: f64, steps: f64) -> i32 {
    *kept += by * steps;
    let whole = kept.trunc();
    *kept -= whole;
    whole as i32
}

/// Text ready to type: one line end, no other control characters.
pub fn plain(text: &str) -> String {
    text.replace("\r\n", "\n").chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t')).collect()
}
