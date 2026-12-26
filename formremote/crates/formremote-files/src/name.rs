use formremote_proto::clean_file_name;

const LONGEST: usize = 200;

/// Turns any text into a bare name that the protocol and every platform take.
/// Folders in front of the name are dropped, never followed.
pub fn clean_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or("");
    let safe: String = last
        .chars()
        .filter_map(|c| match c {
            ':' | '*' | '?' | '"' | '<' | '>' | '|' => Some('_'),
            '.' | ' ' => Some(c),
            c => clean_file_name(c.encode_utf8(&mut [0; 4])).is_ok().then_some(c),
        })
        .collect();
    let edges = ['.', ' '];
    let mut safe = shorten(safe.trim_matches(edges)).trim_matches(edges).to_string();
    if safe.is_empty() {
        safe = "file".into();
    }
    if clean_file_name(&safe).is_err() {
        safe.insert(0, '_');
    }
    if clean_file_name(&safe).is_err() {
        safe = "file".into();
    }
    safe
}

fn shorten(name: &str) -> String {
    if name.len() <= LONGEST {
        return name.into();
    }
    let (stem, ending) = split(name);
    let ending = if ending.len() <= 20 { ending } else { "" };
    let mut end = LONGEST - ending.len();
    let stem = if ending.is_empty() { name } else { stem };
    end = end.min(stem.len());
    while !stem.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{ending}", &stem[..end])
}

/// The name before its ending, and the ending with its dot.
pub(crate) fn split(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(at) if at > 0 => name.split_at(at),
        _ => (name, ""),
    }
}

/// True when the name's ending is one that a double click can start. The window
/// says so before the person accepts.
pub fn can_run(name: &str) -> bool {
    const ENDINGS: &[&str] = &[
        "app", "appimage", "bat", "cmd", "com", "command", "cpl", "deb", "desktop", "dmg", "exe", "hta", "jar", "js",
        "jse", "lnk", "msc", "msi", "msix", "pif", "pkg", "ps1", "py", "reg", "rpm", "run", "scr", "sh", "url", "vbe",
        "vbs", "workflow", "wsf", "wsh",
    ];
    let ending = split(name).1.trim_start_matches('.').to_ascii_lowercase();
    ENDINGS.contains(&ending.as_str())
}

/// A size as a person reads it: `0 bytes`, `1.5 MB`.
pub fn size_text(bytes: u64) -> String {
    if bytes == 1 {
        return "1 byte".into();
    }
    if bytes < 1000 {
        return format!("{bytes} bytes");
    }
    let mut value = bytes as f64;
    let mut unit = "";
    for next in ["KB", "MB", "GB", "TB"] {
        if value < 999.95 {
            break;
        }
        value /= 1000.0;
        unit = next;
    }
    format!("{value:.1} {unit}")
}
