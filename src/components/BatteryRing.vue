<script setup lang="ts">
import { computed } from "vue";

import { LOW_BATTERY, RING } from "../layout";
import type { BatteryPresentation } from "../types";

const props = defineProps<{ battery: BatteryPresentation }>();

const stroke = Math.max(RING.diameter * 0.09, 2);
const radius = (RING.diameter - stroke) / 2;
const circumference = 2 * Math.PI * radius;

const level = computed(() => Math.min(Math.max(props.battery.value, 0), 100) / 100);
const low = computed(() => props.battery.value <= LOW_BATTERY);
const dash = computed(() => `${level.value * circumference} ${circumference}`);
</script>

<template>
  <div class="battery" :class="{ low }" role="img" :aria-label="`${battery.value}%`">
    <svg :width="RING.diameter" :height="RING.diameter" :viewBox="`0 0 ${RING.diameter} ${RING.diameter}`">
      <circle class="track" :cx="RING.diameter / 2" :cy="RING.diameter / 2" :r="radius" :stroke-width="stroke" />
      <circle
        v-if="battery.value > 0"
        class="level"
        :cx="RING.diameter / 2"
        :cy="RING.diameter / 2"
        :r="radius"
        :stroke-width="stroke"
        :stroke-dasharray="dash"
        :transform="`rotate(-90 ${RING.diameter / 2} ${RING.diameter / 2})`"
      />
      <!-- Charging bolt, the same silhouette as the Qt version. -->
      <path
        v-if="battery.charging"
        class="bolt"
        :transform="`translate(${RING.diameter / 2 - 4.3} ${RING.diameter / 2 - 6.5}) scale(8.6 13)`"
        d="M0.62 0 L0 0.58 L0.42 0.58 L0.3 1 L1 0.4 L0.56 0.4 Z"
      />
    </svg>
    <div class="label">
      <span v-if="battery.badge === 'left' || battery.badge === 'right'" class="badge letter">
        {{ battery.badge === "left" ? "L" : "R" }}
      </span>
      <svg v-else-if="battery.badge === 'case'" class="badge" viewBox="0 0 10 10" aria-hidden="true">
        <rect x="0" y="1.4" width="10" height="7.2" rx="2" />
        <rect class="seam" x="0.9" y="3.7" width="8.2" height="0.9" />
      </svg>
      <span>{{ battery.value }}%</span>
    </div>
  </div>
</template>

<style scoped>
.battery {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 4px;
  width: 72px;
}
.track {
  fill: none;
  stroke: var(--battery-border);
  opacity: 0.35;
}
.level {
  fill: none;
  stroke: var(--battery-normal);
  stroke-linecap: round;
  transition: stroke-dasharray 0.4s ease;
}
.low .level {
  stroke: var(--battery-alarm);
}
.low .bolt {
  fill: var(--battery-alarm);
}
.bolt {
  fill: var(--battery-normal);
}
.label {
  display: flex;
  align-items: center;
  gap: 3px;
  font-size: 12px;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}
.badge {
  width: 10px;
  height: 10px;
  fill: var(--main-text);
}
.badge.letter {
  display: inline-grid;
  place-items: center;
  border-radius: 50%;
  background: var(--main-text);
  color: var(--main-surface);
  font-size: 7px;
  font-weight: 700;
}
.seam {
  fill: var(--main-surface);
}
</style>
