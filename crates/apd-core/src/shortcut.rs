//! Global keyboard shortcuts as text, e.g. `Ctrl+Alt+A`, in the form the shortcut plugin reads.

const MODIFIERS: [&str; 4] = ["Ctrl", "Alt", "Shift", "Super"];

fn modifier(part: &str) -> Option<&'static str> {
    match part.to_ascii_lowercase().as_str() {
        "ctrl" | "control" | "strg" => Some("Ctrl"),
        "alt" => Some("Alt"),
        "shift" | "umschalt" => Some("Shift"),
        "super" | "win" | "meta" | "cmd" => Some("Super"),
        _ => None,
    }
}

fn key(part: &str) -> Option<String> {
    let upper = part.to_ascii_uppercase();
    let is_function =
        upper.strip_prefix('F').and_then(|number| number.parse::<u8>().ok()).is_some_and(|n| (1..=24).contains(&n));
    let single = upper.len() == 1 && upper.chars().all(|c| c.is_ascii_alphanumeric());
    (is_function || single).then_some(upper)
}

/// The shortcut in a fixed form (`Ctrl+Alt+Shift+Super+Key`), or `None` when it is not one: it
/// needs at least one of Ctrl, Alt or Super and exactly one key A-Z, 0-9 or F1-F24. An empty
/// text is a valid "no shortcut".
#[must_use]
pub fn normalize(text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() {
        return Some(String::new());
    }
    let mut modifiers = Vec::new();
    let mut keys = Vec::new();
    for part in text.split('+').map(str::trim) {
        if let Some(name) = modifier(part) {
            if !modifiers.contains(&name) {
                modifiers.push(name);
            }
        } else {
            keys.push(key(part)?);
        }
    }
    let [key] = keys.as_slice() else { return None };
    // Shift alone would steal ordinary typing, e.g. capital letters.
    if !modifiers.iter().any(|name| *name != "Shift") {
        return None;
    }
    let ordered: Vec<&str> = MODIFIERS.iter().copied().filter(|name| modifiers.contains(name)).collect();
    Some(format!("{}+{key}", ordered.join("+")))
}
