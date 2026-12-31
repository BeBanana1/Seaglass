import { describe, expect, it } from "vitest";
import { arrow, CENTER, drag, pointAt, ZOOM } from "./coverZoom";

const frame = { left: 100, top: 50, width: 400, height: 400 } as DOMRect;

/** Where a point of the image shows in the frame, both as shares of a side. */
const shown = (origin: number, point: number) => origin + ZOOM * (point - origin);

describe("pointAt", () => {
  it("gives the place of the pointer in the frame", () => {
    expect(pointAt(frame, 300, 250)).toEqual(CENTER);
    expect(pointAt(frame, 100, 450)).toEqual({ x: 0, y: 1 });
  });

  it("stays in the image once the pointer leaves the frame", () => {
    expect(pointAt(frame, 0, 900)).toEqual({ x: 0, y: 1 });
  });

  it("falls back to the middle without a frame", () => {
    expect(pointAt({ ...frame, width: 0 } as DOMRect, 300, 250)).toEqual(CENTER);
  });
});

describe("drag", () => {
  it("keeps what is under the finger under it", () => {
    const moved = drag(CENTER, 60, -30, 400);
    expect(shown(moved.x, 0.5)).toBeCloseTo(0.5 + 60 / 400);
    expect(shown(moved.y, 0.5)).toBeCloseTo(0.5 - 30 / 400);
  });

  it("stops at the edges of the image", () => {
    expect(drag(CENTER, 5000, -5000, 400)).toEqual({ x: 0, y: 1 });
  });

  it("ignores a frame without a size", () => {
    expect(drag(CENTER, 10, 10, 0)).toEqual(CENTER);
  });
});

describe("arrow", () => {
  it("shows what is on that side", () => {
    expect(arrow(CENTER, "ArrowRight")).toEqual({ x: 0.6, y: 0.5 });
    expect(arrow(CENTER, "ArrowUp")).toEqual({ x: 0.5, y: 0.4 });
    expect(arrow({ x: 0, y: 1 }, "ArrowLeft")).toEqual({ x: 0, y: 1 });
  });

  it("leaves the other keys alone", () => {
    expect(arrow(CENTER, "Enter")).toBeNull();
  });
});
