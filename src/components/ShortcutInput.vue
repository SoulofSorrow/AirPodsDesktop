<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";

import { displayShortcut, shortcutFromEvent } from "../shortcut";

const props = defineProps<{ modelValue: string }>();
const emit = defineEmits<{ change: [shortcut: string] }>();
const { t, locale } = useI18n();

const recording = ref(false);
const shown = computed(() =>
  recording.value ? "…" : props.modelValue ? displayShortcut(props.modelValue, locale.value) : t("settings.shortcutNone"),
);

function onKeydown(event: KeyboardEvent): void {
  if (event.key === "Tab") {
    return;
  }
  event.preventDefault();
  if (event.key === "Escape") {
    (event.target as HTMLElement).blur();
    return;
  }
  if (event.key === "Backspace" || event.key === "Delete") {
    emit("change", "");
    (event.target as HTMLElement).blur();
    return;
  }
  const shortcut = shortcutFromEvent(event);
  if (shortcut) {
    emit("change", shortcut);
    (event.target as HTMLElement).blur();
  }
}
</script>

<template>
  <button
    type="button"
    class="shortcut"
    :class="{ recording }"
    @focus="recording = true"
    @blur="recording = false"
    @keydown="onKeydown"
  >
    {{ shown }}
  </button>
</template>

<style scoped>
.shortcut {
  min-width: 140px;
  padding: 5px 10px;
  border: 1px solid var(--control-border);
  border-radius: 6px;
  background: var(--window-background);
  color: inherit;
  font: inherit;
  font-variant-numeric: tabular-nums;
  cursor: pointer;
}
.shortcut.recording {
  border-color: var(--accent);
  outline: 2px solid var(--accent);
}
</style>
