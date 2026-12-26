import { afterEach, describe, expect, it } from "vitest";
import { bandGain, bandLabel, byFrequency, defaultBands, sliderReach, withGain } from "./eqBands";
import { response } from "./eqCurve";
import { i18n } from "./i18n.svelte";
import type { EqFilter } from "./ipc";

const peak = (freq: number, gain: number): EqFilter => ({ kind: "peaking", freq, gain, q: 1 });

afterEach(() => {
  i18n.lang = "fr";
});

describe("eqBands", () => {
  it("starts a profile with ten flat bands, one per octave", () => {
    const bands = defaultBands();
    expect(bands).toHaveLength(10);
    expect(bands.every((f) => f.gain === 0 && f.kind === "peaking")).toBe(true);
    for (let i = 1; i < bands.length; i++) {
      expect(bands[i].freq / bands[i - 1].freq).toBeCloseTo(2, 1);
    }
    const curve = response({ id: 1, name: "x", preamp: null, filters: bands });
    expect(curve.every(([, db]) => Math.abs(db) < 1e-9)).toBe(true);
  });

  it("widens the sliders only for a profile that goes beyond them", () => {
    expect(sliderReach([])).toBe(12);
    expect(sliderReach([peak(100, 12), peak(200, -12)])).toBe(12);
    expect(sliderReach([peak(100, 3), peak(200, -12.1)])).toBe(20);
  });

  it("sorts from bass to treble and keeps each filter's place in the profile", () => {
    const sorted = byFrequency([peak(2386, -2), peak(105, 5), peak(10_000, -1)]);
    expect(sorted.map((b) => b.filter.freq)).toEqual([105, 2386, 10_000]);
    expect(sorted.map((b) => b.index)).toEqual([1, 0, 2]);
  });

  it("sets the gain of one filter without touching the profile", () => {
    const filters = [peak(100, 1), peak(200, 2)];
    expect(withGain(filters, 1, -3)).toEqual([peak(100, 1), peak(200, -3)]);
    expect(filters[1].gain).toBe(2);
  });

  it("writes short frequencies and gains", () => {
    expect(bandLabel(2386)).toBe("2,4k");
    i18n.lang = "en";
    expect([31, 105, 999.7, 1000, 2386, 16_000].map(bandLabel)).toEqual([
      "31",
      "105",
      "1k",
      "1k",
      "2.4k",
      "16k",
    ]);
    expect([3.5, 0, -0.04, -2.1, 12].map(bandGain)).toEqual(["+3.5", "0", "0", "−2.1", "+12"]);
  });
});
