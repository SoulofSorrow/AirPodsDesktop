import { createApp } from "vue";

import { i18n } from "../i18n";
import "../styles/base.css";
import Settings from "./Settings.vue";

createApp(Settings).use(i18n).mount("#app");
