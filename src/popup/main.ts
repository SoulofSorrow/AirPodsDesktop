import { createApp } from "vue";

import { api, events } from "../api";
import { i18n, setLocale } from "../i18n";
import "../styles/base.css";
import { setAppearance } from "../theme";
import Popup from "./Popup.vue";

async function start(): Promise<void> {
  const [info, settings] = await Promise.all([api.appInfo(), api.settings()]);
  await setLocale(info.locale);
  setAppearance(settings.appearanceMode);
  await events.settingsChanged((next) => {
    setAppearance(next.appearanceMode);
    api
      .appInfo()
      .then((current) => setLocale(current.locale))
      .catch((error: unknown) => console.error("Locale refresh failed", error));
  });
  createApp(Popup).use(i18n).mount("#app");
}

start().catch((error: unknown) => console.error("Popup failed to start", error));
