pub(crate) fn tokens(name: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut now = String::new();
    let chars: Vec<char> = name.chars().collect();
    let flush = |now: &mut String, out: &mut Vec<String>| {
        if !now.is_empty() {
            out.push(std::mem::take(now).to_lowercase());
        }
    };
    for (i, c) in chars.iter().enumerate() {
        if !c.is_alphanumeric() {
            flush(&mut now, &mut out);
            continue;
        }
        if let Some(p) = i.checked_sub(1).map(|k| chars[k]).filter(|p| p.is_alphanumeric()) {
            let next_low = chars.get(i + 1).is_some_and(|n| n.is_lowercase());
            let camel = (p.is_lowercase() && c.is_uppercase()) || (p.is_uppercase() && c.is_uppercase() && next_low);
            let digit = p.is_ascii_digit() != c.is_ascii_digit();
            if camel || digit || latin(p) != latin(*c) {
                flush(&mut now, &mut out);
            }
        }
        now.push(*c);
    }
    flush(&mut now, &mut out);
    out
}

pub(crate) fn latin(c: char) -> bool {
    (c as u32) < 0x250
}

pub(crate) fn norm(name: &str) -> String {
    let plain = |c: char| if ('\u{FF10}'..='\u{FF19}').contains(&c) { char::from(b'0' + (c as u32 - 0xFF10) as u8) } else { c };
    name.chars().map(plain).filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}
