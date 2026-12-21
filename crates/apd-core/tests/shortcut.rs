use apd_core::shortcut::normalize;

#[test]
fn normalizes_modifiers_and_keys() {
    assert_eq!(normalize("alt + ctrl + a").as_deref(), Some("Ctrl+Alt+A"));
    assert_eq!(normalize("Strg+Umschalt+F5").as_deref(), Some("Ctrl+Shift+F5"));
    assert_eq!(normalize("Win+1").as_deref(), Some("Super+1"));
    assert_eq!(normalize("Ctrl+Ctrl+B").as_deref(), Some("Ctrl+B"));
    assert_eq!(normalize("  ").as_deref(), Some(""));
}

#[test]
fn rejects_what_cannot_be_a_shortcut() {
    for text in ["A", "Shift+A", "Ctrl+Alt", "Ctrl+A+B", "Ctrl+Enter", "Ctrl+F25", "Ctrl+ä"] {
        assert_eq!(normalize(text), None, "{text}");
    }
}
