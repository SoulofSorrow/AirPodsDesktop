/** Turns a key press into a shortcut such as "Ctrl+Alt+A", or null while only modifiers are held. */
export function shortcutFromEvent(event: Pick<KeyboardEvent, "ctrlKey" | "altKey" | "shiftKey" | "metaKey" | "code">): string | null {
  const key = keyName(event.code);
  if (!key) {
    return null;
  }
  const parts: string[] = [];
  if (event.ctrlKey) parts.push("Ctrl");
  if (event.altKey) parts.push("Alt");
  if (event.shiftKey) parts.push("Shift");
  if (event.metaKey) parts.push("Super");
  // Shift alone would steal ordinary typing.
  if (!parts.some((part) => part !== "Shift")) {
    return null;
  }
  return [...parts, key].join("+");
}

/** Letters, digits and F1-F24 by physical position, so the keyboard layout does not matter. */
function keyName(code: string): string | null {
  const letter = /^Key([A-Z])$/.exec(code);
  if (letter) return letter[1] ?? null;
  const digit = /^Digit([0-9])$/.exec(code);
  if (digit) return digit[1] ?? null;
  const fn = /^F([1-9]|1[0-9]|2[0-4])$/.exec(code);
  if (fn) return code;
  return null;
}

/** Shows a stored shortcut with the names of the user's language, e.g. "Strg" in German. */
export function displayShortcut(shortcut: string, locale: string): string {
  if (!shortcut) return "";
  const german = locale.startsWith("de");
  return shortcut
    .split("+")
    .map((part) => (german && part === "Ctrl" ? "Strg" : german && part === "Shift" ? "Umschalt" : part === "Super" ? "Win" : part))
    .join("+");
}
