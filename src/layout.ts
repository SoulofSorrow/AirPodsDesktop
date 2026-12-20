// Geometry of the battery popup, measured from the iOS sheet like the Qt version.

export const WINDOW = { width: 320, height: 330, radius: 32 } as const;
/** The box the device picture is centred in. */
export const VIEW = { left: 30, top: 117, width: 260, height: 110 } as const;
export const RING = { diameter: 28, rowTop: 227, rowWidth: 72 } as const;

/**
 * The still scene shows the left pod, the right pod and the case in a row, 26 pt apart, centred on
 * a common line, like the iOS sheet. Sizes are in pixels of the 3x pictures it is built from.
 */
export const STILL = { gap: 78, rowHeight: 392 } as const;

export interface Size {
  width: number;
  height: number;
}

export interface StillLayout {
  /** Width of the whole row, in pixels of the pictures. */
  width: number;
  /** Left edge and top edge of each picture, as fractions of the row. */
  parts: { left: number; top: number; width: number; height: number }[];
  leftCenter: number;
  rightCenter: number;
  caseCenter: number;
}

export function stillLayout(left: Size, right: Size, caseBox: Size): StillLayout {
  const width = left.width + STILL.gap + right.width + STILL.gap + caseBox.width;
  let x = 0;
  const parts: StillLayout["parts"] = [];
  const centers: number[] = [];
  for (const part of [left, right, caseBox]) {
    parts.push({
      left: x / width,
      top: (STILL.rowHeight - part.height) / 2 / STILL.rowHeight,
      width: part.width / width,
      height: part.height / STILL.rowHeight,
    });
    centers.push((x + part.width / 2) / width);
    x += part.width + STILL.gap;
  }
  return { width, parts, leftCenter: centers[0] ?? 0, rightCenter: centers[1] ?? 0, caseCenter: centers[2] ?? 0 };
}

/** Width of the device picture for a picture aspect ratio, never wider than the view. */
export function mediaWidth(aspect: number): number {
  return Math.min(VIEW.width, Math.round(VIEW.height * aspect));
}

/**
 * Left edge of an element of `width` centred under `fraction` of the media, kept inside the
 * window.
 */
export function centredUnder(fraction: number, width: number, media: number): number {
  const mediaLeft = VIEW.left + (VIEW.width - media) / 2;
  const left = Math.round(mediaLeft + fraction * media - width / 2);
  return Math.min(Math.max(left, 0), WINDOW.width - width);
}

/** A battery at or below this level is drawn in the alarm colour. */
export const LOW_BATTERY = 20;
