<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";

import type { BatterySample } from "../types";

const props = defineProps<{ samples: BatterySample[]; now: number }>();
const { t } = useI18n();

const WIDTH = 480;
const HEIGHT = 140;
const PAD = { left: 32, right: 8, top: 8, bottom: 20 };
const SPAN = 24 * 60 * 60;

const plot = { width: WIDTH - PAD.left - PAD.right, height: HEIGHT - PAD.top - PAD.bottom };
const x = (time: number): number => PAD.left + ((time - (props.now - SPAN)) / SPAN) * plot.width;
const y = (level: number): number => PAD.top + (1 - level / 100) * plot.height;

type Part = "left" | "right" | "case";
const parts: { key: Part; label: string; className: string }[] = [
  { key: "left", label: "tray.left", className: "left" },
  { key: "right", label: "tray.right", className: "right" },
  { key: "case", label: "tray.case", className: "case" },
];

/** One path per part; a gap of more than five minutes (disconnected) breaks the line. */
function path(part: Part): string {
  let d = "";
  let previous: number | null = null;
  for (const sample of props.samples) {
    const level = sample[part];
    if (level === null || sample.time < props.now - SPAN) {
      previous = null;
      continue;
    }
    const command = previous === null || sample.time - previous > 300 ? "M" : "L";
    d += `${command}${x(sample.time).toFixed(1)},${y(level).toFixed(1)}`;
    previous = sample.time;
  }
  return d;
}

const paths = computed(() => parts.map((part) => ({ ...part, d: path(part.key) })));
const hours = computed(() =>
  [24, 18, 12, 6, 0].map((ago) => ({ ago, x: x(props.now - ago * 3600), label: ago === 0 ? "0" : `-${ago}h` })),
);
</script>

<template>
  <figure class="chart">
    <svg :viewBox="`0 0 ${WIDTH} ${HEIGHT}`" role="img" :aria-label="t('settings.batteryHistory')">
      <g class="grid">
        <line v-for="level in [0, 50, 100]" :key="level" :x1="PAD.left" :x2="WIDTH - PAD.right" :y1="y(level)" :y2="y(level)" />
        <text v-for="level in [0, 50, 100]" :key="`t${level}`" :x="PAD.left - 4" :y="y(level) + 3" text-anchor="end">{{ level }}%</text>
        <text v-for="hour in hours" :key="hour.ago" :x="hour.x" :y="HEIGHT - 4" text-anchor="middle">{{ hour.label }}</text>
      </g>
      <path v-for="line in paths" :key="line.key" :d="line.d" :class="line.className" />
    </svg>
    <figcaption>
      <span v-for="line in paths" :key="line.key" class="legend" :class="line.className">{{ t(line.label) }}</span>
    </figcaption>
  </figure>
</template>

<style scoped>
.chart {
  margin: 0;
}
svg {
  width: 100%;
  height: auto;
}
.grid line {
  stroke: var(--separator);
  stroke-width: 1;
}
.grid text {
  fill: var(--text-secondary);
  font-size: 10px;
}
path {
  fill: none;
  stroke-width: 2;
  stroke-linejoin: round;
}
.left {
  stroke: var(--accent);
  --swatch: var(--accent);
}
.right {
  stroke: var(--battery-normal);
  --swatch: var(--battery-normal);
}
.case {
  stroke: var(--text-secondary);
  --swatch: var(--text-secondary);
  stroke-dasharray: 4 3;
}
figcaption {
  display: flex;
  gap: 16px;
  font-size: 12px;
}
.legend::before {
  content: "";
  display: inline-block;
  width: 12px;
  height: 3px;
  margin-right: 6px;
  vertical-align: middle;
  background: var(--swatch);
}
</style>
