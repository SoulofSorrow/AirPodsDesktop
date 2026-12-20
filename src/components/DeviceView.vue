<script setup lang="ts">
import { computed, ref, watch } from "vue";

import { mediaWidth, stillLayout, VIEW, type Size, type StillLayout } from "../layout";
import type { AnimationPresentation } from "../types";

const props = defineProps<{
  animation: AnimationPresentation;
  /** Show the still row of pods and case instead of the turntable video. */
  still: boolean;
  playing: boolean;
}>();

const emit = defineEmits<{ layout: [layout: StillLayout | null] }>();

const video = ref<HTMLVideoElement | null>(null);
const sizes = ref<Size[] | null>(null);

const layout = computed<StillLayout | null>(() => {
  const [left, right, caseBox] = sizes.value ?? [];
  return left && right && caseBox ? stillLayout(left, right, caseBox) : null;
});
const showStill = computed(() => props.still && layout.value !== null);

const width = computed(() => {
  const aspect = showStill.value && layout.value
    ? layout.value.width / 392
    : props.animation.sourceWidth / props.animation.sourceHeight;
  return mediaWidth(aspect);
});

function loadSize(source: string): Promise<Size> {
  return new Promise((resolve, reject) => {
    const image = new Image();
    image.onload = () => resolve({ width: image.naturalWidth, height: image.naturalHeight });
    image.onerror = () => reject(new Error(`cannot load ${source}`));
    image.src = source;
  });
}

watch(
  () => props.animation.still,
  async (still) => {
    sizes.value = null;
    if (!still) {
      return;
    }
    try {
      sizes.value = await Promise.all([loadSize(still.left), loadSize(still.right), loadSize(still.caseBox)]);
    } catch (error) {
      console.warn("Still pictures unavailable", error);
    }
  },
  { immediate: true },
);

watch(layout, (value) => emit("layout", showStill.value ? value : null));
watch(showStill, (value) => emit("layout", value ? layout.value : null));

// Play only while the popup is visible, so a hidden window costs nothing.
watch(
  [() => props.playing, showStill, video],
  ([playing, still, element]) => {
    if (!element) {
      return;
    }
    if (playing && !still) {
      element.play().catch((error: unknown) => console.warn("Video playback failed", error));
    } else {
      element.pause();
    }
  },
  { immediate: true },
);

defineExpose({ width });
</script>

<template>
  <div class="view" :style="{ width: `${width}px`, height: `${VIEW.height}px` }">
    <Transition name="fade" mode="out-in">
      <div v-if="showStill && layout" key="still" class="still">
        <img
          v-for="(part, index) in layout.parts"
          :key="index"
          :src="[animation.still!.left, animation.still!.right, animation.still!.caseBox][index]"
          alt=""
          :style="{
            left: `${part.left * 100}%`,
            top: `${part.top * 100}%`,
            width: `${part.width * 100}%`,
            height: `${part.height * 100}%`,
          }"
        />
      </div>
      <video
        v-else
        :key="animation.video"
        ref="video"
        :src="animation.video"
        :poster="animation.poster"
        muted
        loop
        playsinline
        disablepictureinpicture
        preload="auto"
      />
    </Transition>
  </div>
</template>

<style scoped>
.view {
  position: relative;
  margin: 0 auto;
}
video,
.still {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
}
video {
  object-fit: contain;
}
.still img {
  position: absolute;
}
</style>
