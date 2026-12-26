// Equalizer sliders (#364): one per filter of the profile, setting its gain. The bounds of a
// filter are those of `player::eq`, checked again by the backend.

import type { EqFilter } from "./ipc";
import { num } from "./i18n.svelte";

/** Bands of a new profile: one per octave. */
const BANDS_HZ = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16_000];
/** Width of one octave. */
const BAND_Q = 1.41;
/** Usual reach of the sliders, in dB… */
const REACH = 12;
/** …and the largest gain a filter can have. */
const MAX_GAIN = 20;

/** Filters of a new profile, all at 0 dB: they change nothing until a slider moves. */
export function defaultBands(): EqFilter[] {
  return BANDS_HZ.map((freq) => ({ kind: "peaking", freq, gain: 0, q: BAND_Q }));
}

/** Reach of the sliders, in dB on each side of 0: wider for a profile that already goes
 *  further than usual. */
export function sliderReach(filters: EqFilter[]): number {
  return filters.some((f) => Math.abs(f.gain) > REACH) ? MAX_GAIN : REACH;
}

/** Filters from bass to treble, each with its place in the profile. */
export function byFrequency(filters: EqFilter[]): { filter: EqFilter; index: number }[] {
  return filters
    .map((filter, index) => ({ filter, index }))
    .sort((a, b) => a.filter.freq - b.filter.freq);
}

export function withGain(filters: EqFilter[], index: number, gain: number): EqFilter[] {
  return filters.map((f, i) => (i === index ? { ...f, gain } : f));
}

/** Frequency under a slider: "62", "2.4k". */
export function bandLabel(hz: number): string {
  // 999.6 Hz would round to "1,000".
  if (Math.round(hz) < 1000) return num(Math.round(hz));
  return `${num(hz / 1000, { maximumFractionDigits: 1 })}k`;
}

/** Gain above a slider, without the unit: "+3.5", "0", "−2.1". */
export function bandGain(db: number): string {
  const rounded = Math.round(db * 10) / 10;
  if (rounded === 0) return "0";
  return `${rounded < 0 ? "−" : "+"}${num(Math.abs(rounded))}`;
}
