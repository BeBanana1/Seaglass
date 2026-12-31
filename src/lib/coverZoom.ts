// Zoom in an enlarged cover (#494, components/CoverView.svelte): the image is scaled inside its
// frame, around a point given as a share of each side (0 = left or top, 1 = right or bottom), as
// `transform-origin` takes it. Moving that point is what moves the image. Pure logic, tested.

export interface Point {
  x: number;
  y: number;
}

export const ZOOM = 2.5;
export const CENTER: Point = { x: 0.5, y: 0.5 };
/** One press of an arrow key. */
const KEY_STEP = 0.1;

const share = (n: number) => Math.min(1, Math.max(0, n));

/** The point under the pointer: at the edge of the frame, the edge of the image shows. */
export function pointAt(frame: DOMRect, clientX: number, clientY: number): Point {
  if (!frame.width || !frame.height) return CENTER;
  return {
    x: share((clientX - frame.left) / frame.width),
    y: share((clientY - frame.top) / frame.height),
  };
}

/** The image follows a finger moved by `dx`, `dy` pixels in a frame of `side` pixels. */
export function drag(from: Point, dx: number, dy: number, side: number): Point {
  if (!side) return from;
  // The point moves by `d`, the image by `d * (1 - ZOOM)`.
  const span = side * (ZOOM - 1);
  return { x: share(from.x - dx / span), y: share(from.y - dy / span) };
}

const ARROWS: Record<string, Point> = {
  ArrowLeft: { x: -KEY_STEP, y: 0 },
  ArrowRight: { x: KEY_STEP, y: 0 },
  ArrowUp: { x: 0, y: -KEY_STEP },
  ArrowDown: { x: 0, y: KEY_STEP },
};

/** The point after an arrow key, `null` for any other key. */
export function arrow(from: Point, key: string): Point | null {
  const step = ARROWS[key];
  return step ? { x: share(from.x + step.x), y: share(from.y + step.y) } : null;
}
