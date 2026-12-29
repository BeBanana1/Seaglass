// Settings saved as a whole, one save at a time (#364). The backend runs each command in a task
// of its own: two saves sent together may be applied in either order, and the older one win.

/** What changes, or how to work it out from the settings last asked for: a switch pressed twice
 *  comes back to where it was, whatever is saved by then. */
export type Change<T> = Partial<T> | ((latest: T) => Partial<T>);

export class SaveQueue<T extends object> {
  /** Settings as last asked for, ahead of the saved ones while a save is running. Every change
   *  starts from them, so that two close together do not undo each other. */
  latest: T;
  /** Changes made since the last send, on their own: a refused save takes only its own away. */
  #waiting: Partial<T> | null = null;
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
  save(change: Change<T>): Promise<void> {
    const asked = typeof change === "function" ? change(this.latest) : change;
    this.latest = { ...this.latest, ...asked };
    this.#waiting = { ...this.#waiting, ...asked };
    return (this.#running ??= this.#run());
  }

  async #run() {
    try {
      while (this.#waiting) {
        this.#waiting = null;
        await this.send(this.latest);
        this.#rebase();
      }
    } finally {
      this.#waiting = null;
      this.#running = null;
      this.#rebase();
    }
  }

  /** What was really saved, with the changes made meanwhile: a refused one is dropped. */
  #rebase() {
    this.latest = { ...this.saved(), ...this.#waiting };
  }
}
