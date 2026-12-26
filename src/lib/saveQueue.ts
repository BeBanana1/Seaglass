// Settings saved as a whole, one save at a time (#364). The backend runs each command in a task
// of its own: two saves sent together may be applied in either order, and the older one win.

export class SaveQueue<T extends object> {
  /** Settings as last asked for, ahead of the saved ones while a save is running. Every change
   *  starts from them, so that two close together do not undo each other. */
  latest: T;
  #waiting = false;
  #running: Promise<void> | null = null;

  /** `send` resolves once done, refused or not; `saved` then gives what was really saved. */
  constructor(
    private readonly send: (value: T) => Promise<void>,
    private readonly saved: () => T,
  ) {
    this.latest = saved();
  }

  /** The saved settings changed, from here or elsewhere. */
  received(value: T) {
    if (!this.#running) this.latest = value;
  }

  /** Resolves once nothing is left to save. Changes made during a save go out together. */
  save(change: Partial<T>): Promise<void> {
    this.latest = { ...this.latest, ...change };
    this.#waiting = true;
    return (this.#running ??= this.#run());
  }

  async #run() {
    try {
      while (this.#waiting) {
        this.#waiting = false;
        await this.send(this.latest);
      }
    } finally {
      this.#waiting = false;
      this.#running = null;
      // A refused change is dropped.
      this.latest = this.saved();
    }
  }
}
