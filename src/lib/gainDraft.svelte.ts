// Gains being set on the equalizer sliders (#364): shown and heard at every step, saved once the
// gesture is over. A save makes the player load the next track again, a gain only heard does not.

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
  /** Same filters while they still have to be heard. */
  #unheard: EqFilter[] | null = null;
  /** Gains on their way to the player. */
  #hearing: Promise<void> | null = null;

  /** `save` resolves once the profile shown is the saved one, or the one before on failure;
   *  `hear` once the player has the gains. */
  constructor(
    private readonly save: (filters: EqFilter[]) => Promise<void>,
    private readonly hear: (filters: EqFilter[]) => Promise<void>,
  ) {}

  /** A slider moved; `saved`: the profile's filters. */
  set(saved: EqFilter[], index: number, gain: number) {
    this.filters = this.#unsaved = withGain(this.filters ?? saved, index, gain);
    this.#hear(this.filters);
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
    this.#unsaved = this.#unheard = null;
    try {
      // They would otherwise be heard after the saved ones.
      if (this.#hearing) await this.#hearing;
      await this.save(filters);
    } finally {
      if (this.filters === filters) this.filters = null;
      // Moved again meanwhile: the draft is still ahead of the profile, and the settings just
      // saved replaced the gains heard.
      else if (this.#unsaved) this.#hear(this.#unsaved);
    }
  }

  /** One call at a time, then the latest gains: two sent together could be applied in either
   *  order. */
  #hear(filters: EqFilter[]) {
    this.#unheard = filters;
    if (!this.#hearing) void this.#sendUnheard();
  }

  async #sendUnheard() {
    while (this.#unheard) {
      const filters = this.#unheard;
      this.#unheard = null;
      // Not heard, still saved on release.
      this.#hearing = this.hear(filters).catch(() => {});
      await this.#hearing;
    }
    this.#hearing = null;
  }
}
