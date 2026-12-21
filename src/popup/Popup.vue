<script setup lang="ts">
import { getCurrentWindow } from "@tauri-apps/api/window";
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";

import { api, events } from "../api";
import BatteryRing from "../components/BatteryRing.vue";
import DeviceView from "../components/DeviceView.vue";
import { centredUnder, mediaWidth, RING, type StillLayout } from "../layout";
import type { BatteryPresentation, Notice, PopupShow, Presentation } from "../types";

const { t } = useI18n();

/** Popup hides itself after this long, unless hovered. */
const AUTO_HIDE_MS = 10_000;
/** An open case keeps the popup at most this long, in case its closing is never seen. */
const LID_HOLD_MS = 90_000;
const SLIDE_OUT_MS = 250;

const presentation = ref<Presentation | null>(null);
const visible = ref(false);
const leaving = ref(false);
const hovered = ref(false);
const lidOpen = ref(false);
const still = ref<StillLayout | null>(null);
/** A quick connect message; cleared when the popup closes or opens for the batteries. */
const notice = ref<Notice | null>(null);
let hideTimer: number | undefined;
let leaveTimer: number | undefined;
const unlisten: (() => void)[] = [];

const title = computed(() => {
  const value = presentation.value;
  if (!value) {
    return "";
  }
  return value.title ?? t(`status.${value.status}`);
});

const scene = computed(() => presentation.value?.scene ?? "podsInCase");
const animation = computed(() => presentation.value?.animation ?? null);
const showStill = computed(() => scene.value === "onePodOut");

const media = computed(() => {
  const value = animation.value;
  if (!value) {
    return 0;
  }
  return still.value ? mediaWidth(still.value.width / 392) : mediaWidth(value.sourceWidth / value.sourceHeight);
});

interface PlacedRing {
  key: string;
  battery: BatteryPresentation;
  left: number;
}

// Like iOS each ring sits under the object it describes. In the still scene each pod has its own
// ring under its own picture; elsewhere the pod rings share the pods' turntable axis.
const rings = computed<PlacedRing[]>(() => {
  const value = presentation.value;
  if (!value || !animation.value) {
    return [];
  }
  const placed: PlacedRing[] = [];
  const pods = [value.leftBattery, value.rightBattery].filter((battery) => battery.visible);
  const podsCenter = still.value ? (still.value.leftCenter + still.value.rightCenter) / 2 : animation.value.podsCenter;
  const caseCenter = still.value ? still.value.caseCenter : animation.value.caseCenter;

  if (still.value && value.leftBattery.visible && value.rightBattery.visible) {
    placed.push(
      { key: "left", battery: value.leftBattery, left: centredUnder(still.value.leftCenter, RING.rowWidth, media.value) },
      { key: "right", battery: value.rightBattery, left: centredUnder(still.value.rightCenter, RING.rowWidth, media.value) },
    );
  } else {
    const pairWidth = pods.length * RING.rowWidth;
    const start = centredUnder(podsCenter, pairWidth, media.value);
    pods.forEach((battery, index) =>
      placed.push({ key: battery.badge === "left" ? "left" : "right", battery, left: start + index * RING.rowWidth }),
    );
  }
  if (value.caseBattery.visible && caseCenter !== null) {
    placed.push({ key: "case", battery: value.caseBattery, left: centredUnder(caseCenter, RING.rowWidth, media.value) });
  }
  return placed;
});

function clearTimer(): void {
  window.clearTimeout(hideTimer);
  hideTimer = undefined;
}

/** Re-arms the auto-hide: held while hovered, longer while the case is open. */
function armTimer(): void {
  clearTimer();
  if (!visible.value || hovered.value) {
    return;
  }
  hideTimer = window.setTimeout(hide, lidOpen.value ? LID_HOLD_MS : AUTO_HIDE_MS);
}

function show(request?: PopupShow): void {
  // Opened for the batteries, e.g. after quick connect succeeded: an older message is stale.
  if (request?.activate) {
    notice.value = null;
  }
  // A show during the slide-out cancels hiding the window.
  window.clearTimeout(leaveTimer);
  leaving.value = false;
  visible.value = true;
  armTimer();
}

function hide(): void {
  if (leaving.value) {
    return;
  }
  if (!visible.value) {
    // The window may still be shown without its sheet, e.g. after a hide that raced a show:
    // hide it, or it stays an invisible area that ignores every tray click.
    api.hidePopup().catch((error: unknown) => console.error("hide_popup failed", error));
    return;
  }
  clearTimer();
  leaving.value = true;
  leaveTimer = window.setTimeout(() => {
    visible.value = false;
    leaving.value = false;
    notice.value = null;
    api.hidePopup().catch((error: unknown) => console.error("hide_popup failed", error));
  }, SLIDE_OUT_MS);
}

function apply(next: Presentation): void {
  presentation.value = next;
  // The lid is only advertised while both pods are in the case; with pods out the last state
  // stands, so an opened case keeps the popup while they come out.
  if (next.lidOpened !== null) {
    lidOpen.value = next.lidOpened;
  }
  if (next.status !== "connected") {
    lidOpen.value = false;
  }
  armTimer();
}

function setHovered(value: boolean): void {
  hovered.value = value;
  armTimer();
}

onMounted(async () => {
  unlisten.push(
    await events.presentation(apply),
    await events.popupShow(show),
    await events.popupHide(hide),
    await events.notice((next) => {
      notice.value = next;
      armTimer();
    }),
  );
  apply(await api.presentation());
  window.addEventListener("keydown", (event) => event.key === "Escape" && hide());
  // The window may have been shown before the listeners were ready, e.g. at the first start.
  if (await getCurrentWindow().isVisible()) {
    show();
  }
});

onBeforeUnmount(() => {
  clearTimer();
  window.clearTimeout(leaveTimer);
  unlisten.forEach((stop) => stop());
});
</script>

<template>
  <main
    v-if="presentation"
    class="sheet"
    :class="{ shown: visible && !leaving, leaving }"
    @mouseenter="setHovered(true)"
    @mouseleave="setHovered(false)"
  >
    <h1 class="title" :title="title">{{ title }}</h1>
    <button class="close" type="button" :aria-label="t('popup.close')" @click="hide">
      <svg viewBox="0 0 10 10" aria-hidden="true"><path d="M2 2 L8 8 M8 2 L2 8" /></svg>
    </button>

    <div class="device">
      <Transition name="fade" mode="out-in">
        <DeviceView
          v-if="animation"
          :key="animation.video"
          :animation="animation"
          :still="showStill"
          :playing="visible"
          @layout="still = $event"
        />
      </Transition>
    </div>

    <TransitionGroup name="fade" tag="div" class="rings">
      <BatteryRing
        v-for="ring in rings"
        :key="ring.key"
        :battery="ring.battery"
        class="ring"
        :style="{ left: `${ring.left}px` }"
      />
    </TransitionGroup>

    <Transition name="fade">
      <p v-if="notice" class="notice" :class="{ warning: notice.warning }" role="status">
        <span v-if="notice.busy" class="spinner" aria-hidden="true" />
        {{ notice.text }}
      </p>
    </Transition>

    <button v-if="presentation.showBindButton" class="bind" type="button" @click="api.openSettings('device')">
      {{ t("popup.bind") }}
    </button>
  </main>
</template>

<style scoped>
.sheet {
  position: relative;
  width: 320px;
  height: 330px;
  border-radius: 32px;
  background: var(--main-surface);
  color: var(--main-text);
  overflow: hidden;
  transform: translateY(110%);
  transition: transform 0.5s cubic-bezier(0.16, 1, 0.3, 1);
}
.sheet.shown {
  transform: translateY(0);
}
.sheet.leaving {
  transition: transform 0.25s cubic-bezier(0.32, 0, 0.67, 0);
  transform: translateY(110%);
}
.title {
  position: absolute;
  top: 26px;
  left: 70px;
  width: 180px;
  margin: 0;
  font-size: 20px;
  font-weight: 600;
  line-height: 1.2;
  text-align: center;
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  overflow: hidden;
}
.close {
  position: absolute;
  top: 23px;
  right: 23px;
  width: 24px;
  height: 24px;
  border: none;
  border-radius: 50%;
  background: var(--close-background);
  display: grid;
  place-items: center;
  cursor: pointer;
}
.close:hover {
  background: var(--close-hover);
}
.close svg {
  width: 10px;
  height: 10px;
  stroke: var(--close-glyph);
  stroke-width: 1.6;
  stroke-linecap: round;
}
.device {
  position: absolute;
  top: 117px;
  left: 30px;
  width: 260px;
  height: 110px;
}
.ring {
  position: absolute;
  top: 227px;
  transition: left 0.3s ease;
}
.notice {
  position: absolute;
  left: 20px;
  right: 20px;
  bottom: 10px;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
  margin: 0;
  padding: 4px 10px;
  border-radius: 10px;
  background: var(--close-background);
  color: var(--main-text);
  font-size: 11px;
  line-height: 1.3;
  text-align: center;
}
.notice.warning {
  color: var(--battery-alarm);
}
.spinner {
  flex: none;
  width: 10px;
  height: 10px;
  border: 2px solid currentColor;
  border-right-color: transparent;
  border-radius: 50%;
  animation: spin 0.8s linear infinite;
}
@keyframes spin {
  to {
    transform: rotate(360deg);
  }
}
.bind {
  position: absolute;
  left: 40px;
  top: 249px;
  width: 240px;
  height: 40px;
  border: none;
  border-radius: 12px;
  background: var(--accent);
  color: #fff;
  font: inherit;
  font-weight: 600;
  cursor: pointer;
}
</style>
