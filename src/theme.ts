import type { AppearanceMode } from "./types";

const darkQuery = window.matchMedia("(prefers-color-scheme: dark)");
let mode: AppearanceMode = "system";

function apply(): void {
  const dark = mode === "dark" || (mode === "system" && darkQuery.matches);
  document.documentElement.dataset.theme = dark ? "dark" : "light";
}

darkQuery.addEventListener("change", apply);

/** Follows Windows unless the user picked light or dark. */
export function setAppearance(next: AppearanceMode): void {
  mode = next;
  apply();
}

apply();
