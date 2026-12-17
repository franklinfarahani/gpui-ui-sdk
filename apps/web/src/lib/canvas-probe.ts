// Small checks on canvas pixels. Pure, so tests feed them arrays.

/** True when no pixel has any alpha or color. A canvas read outside its frame comes back this way. */
export function isBlank(pixels: ArrayLike<number>) {
  for (let i = 0; i < pixels.length; i++) if (pixels[i] !== 0) return false;
  return true;
}

/** True when two samples of the same size match, so the demo drew nothing new between them. */
export function sameFrame(a: ArrayLike<number>, b: ArrayLike<number>) {
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) return false;
  return true;
}

export const sampleSize = { width: 48, height: 24 };

/** Reads a coarse copy of a canvas, or undefined when the browser refuses or it reads blank. */
export function sample(canvas: HTMLCanvasElement) {
  try {
    const scratch = canvas.ownerDocument.createElement("canvas");
    scratch.width = sampleSize.width;
    scratch.height = sampleSize.height;
    const context = scratch.getContext("2d", { willReadFrequently: true })!;
    context.drawImage(canvas, 0, 0, scratch.width, scratch.height);
    const { data } = context.getImageData(0, 0, scratch.width, scratch.height);
    return isBlank(data) ? undefined : data;
  } catch {
    return undefined;
  }
}

/** True when two samples prove the demo drew something new, which only a scroll in it explains. */
export function demoScrolled(before?: ArrayLike<number>, after?: ArrayLike<number>) {
  return !!before && !!after && !sameFrame(before, after);
}
