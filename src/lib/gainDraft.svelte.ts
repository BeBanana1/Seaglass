// Gains being set on the equalizer sliders (#364). Each save makes mpv rebuild its filters and
// load the next track again: the values of a gesture stay here, shown at once, and only the
// last one is saved.

import { withGain } from "./eqBands";
import type { EqFilter } from "./ipc";

/** Keyboard: every arrow press is a change of its own, so the save waits for the last one. */
export const KEYBOARD_DELAY_MS = 400;

export class GainDraft {
  /** Filters with the gains being set; `null`: nothing pending, the profile is up to date. */
  filters = $state.raw<EqFilter[] | null>(null);
  /** Same filters while they still have to be saved. Not read from `filters`: as a component goes
   *  away, Svelte gives the value a state had before the change that removes it. */
  #unsaved: EqFilter[] | null = null;
  #timer: ReturnType<typeof setTimeout> | undefined;

  /** `save` resolves once the profile shown is the saved one, or the one before on failure. */
  constructor(private readonly save: (filters: EqFilter[]) => Promise<void>) {}

  /** A slider moved; `saved`: the profile's filters. */
  set(saved: EqFilter[], index: number, gain: number) {
    this.filters = this.#unsaved = withGain(this.filters ?? saved, index, gain);
  }

  /** Filters edited in the table, from those shown: they carry the gains still pending, which must
   *  not be saved on top of them later. */
  replace(filters: EqFilter[]): Promise<void> {
    this.filters = this.#unsaved = filters;
    return this.saveNow();
  }

  /** The save can wait for another key press. */
  saveSoon() {
    clearTimeout(this.#timer);
    this.#timer = setTimeout(() => void this.saveNow(), KEYBOARD_DELAY_MS);
  }

  /** The gesture is over. Does nothing without an unsaved gain. */
  async saveNow() {
    clearTimeout(this.#timer);
    const filters = this.#unsaved;
    if (!filters) return;
    this.#unsaved = null;
    try {
      await this.save(filters);
    } finally {
      // Moved again meanwhile: the draft is still ahead of the profile.
      if (this.filters === filters) this.filters = null;
    }
  }
}
