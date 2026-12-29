/** Seconds an arrow key moves the playback position by (#414), like the volume's step of 5. */
const STEP = 5;

/** A press following the last seek this closely starts from where it led: the new position may not
 *  be back yet. */
const FOLLOWS_MS = 600;

/** A slider treats ↑ like → and ↓ like ←. */
const DIRECTIONS: Record<string, 1 | -1 | undefined> = {
  ArrowRight: 1,
  ArrowUp: 1,
  ArrowLeft: -1,
  ArrowDown: -1,
};

type Key = Pick<
  KeyboardEvent,
  "key" | "repeat" | "altKey" | "ctrlKey" | "metaKey" | "shiftKey" | "preventDefault"
>;

/** What plays when a key is pressed. */
interface Playing {
  position: number;
  duration: number;
  track: number;
}

/** Arrows on the progress bar: a key moves it for as long as it is held, and playback only once it
 *  is released. Times (`now`) in milliseconds. */
export class ArrowSeek {
  #held: string | null = null;
  #to = 0;
  #track = 0;
  #soughtAt = -Infinity;

  /** An arrow is held: the bar shows where it leads. */
  get held(): boolean {
    return this.#held !== null;
  }

  /** Key pressed or repeated: position to show, `null` if it changes nothing. The arrows with a
   *  modifier are the app's shortcuts. */
  press(e: Key, { position, duration, track }: Playing, now: number): number | null {
    const direction = DIRECTIONS[e.key];
    if (!direction || e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return null;
    // Not the slider's own step, meant for the mouse: 0.1 s.
    e.preventDefault();
    if (track !== this.#track) this.forget();
    // Held since the track before: nothing until it is pressed again.
    if (e.repeat && !this.held) return null;
    const follows = this.held || now - this.#soughtAt < FOLLOWS_MS;
    this.#to = Math.max(0, Math.min(duration, (follows ? this.#to : position) + direction * STEP));
    this.#held = e.key;
    this.#track = track;
    return this.#to;
  }

  /** Key released: position to seek to, if it is the one that moves the bar. */
  release(e: Pick<KeyboardEvent, "key">, track: number, now: number): number | null {
    return e.key === this.#held ? this.leave(track, now) : null;
  }

  /** The bar loses the focus, or the key is released: position to seek to, if one was held. */
  leave(track: number, now: number): number | null {
    if (!this.held) return null;
    this.#held = null;
    if (track !== this.#track) return null;
    this.#soughtAt = now;
    return this.#to;
  }

  /** Another track plays, or the bar was moved otherwise. */
  forget() {
    this.#held = null;
    this.#soughtAt = -Infinity;
  }
}
