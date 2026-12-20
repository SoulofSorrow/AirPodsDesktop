import { createI18n } from "vue-i18n";

import en from "./locales/en.json";

type Messages = Record<string, string>;

// Every other locale is loaded on demand.
const loaders = import.meta.glob<Messages>(["./locales/*.json", "!./locales/en.json"], { import: "default" });

/** Locales the app is translated to, as `de_DE`. */
export const availableLocales: string[] = [
  "en",
  ...Object.keys(loaders).map((path) => path.replace("./locales/", "").replace(".json", "")),
].sort();

// Keys contain dots, so they are looked up flat rather than as nested paths.
export const i18n = createI18n({
  legacy: false,
  locale: "en" as string,
  fallbackLocale: "en",
  messages: { en } as Record<string, Messages>,
  messageResolver: (messages: unknown, key: string) => (messages as Messages)[key] ?? null,
  missingWarn: false,
  fallbackWarn: false,
});

/** BCP 47 tag of a locale such as `de_DE`, for `Intl` and the `lang` attribute. */
export function toLanguageTag(locale: string): string {
  return locale.replace("_", "-");
}

export async function setLocale(locale: string): Promise<void> {
  const loader = loaders[`./locales/${locale}.json`];
  const resolved = loader ? locale : "en";
  if (loader && !i18n.global.availableLocales.includes(locale)) {
    i18n.global.setLocaleMessage(locale, await loader());
  }
  i18n.global.locale.value = resolved;
  document.documentElement.lang = toLanguageTag(resolved);
}

/** The name of a language in that language, e.g. "Deutsch". */
export function nativeName(locale: string): string {
  const tag = toLanguageTag(locale);
  try {
    const name = new Intl.DisplayNames([tag], { type: "language" }).of(tag) ?? locale;
    return name.charAt(0).toLocaleUpperCase(tag) + name.slice(1);
  } catch {
    return locale;
  }
}
