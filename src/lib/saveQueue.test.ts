import { describe, expect, it } from "vitest";
import { SaveQueue } from "./saveQueue";

type Settings = { a: number; b: number };

/** Backend whose saves end when told to; `refuse` leaves the settings as they were. */
function backend() {
  let saved: Settings = { a: 0, b: 0 };
  const sent: Settings[] = [];
  const pending: (() => void)[] = [];
  const queue = new SaveQueue<Settings>(
    (value) =>
      new Promise((resolve) => {
        sent.push(value);
        pending.push(() => {
          if (value.a >= 0) saved = value;
          resolve();
        });
      }),
    () => saved,
  );
  const finish = async () => {
    pending.shift()?.();
    await new Promise((r) => setTimeout(r));
  };
  return { queue, sent, finish, saved: () => saved };
}

describe("SaveQueue", () => {
  it("never sends a save while another one is running", async () => {
    const { queue, sent, finish, saved } = backend();
    const first = queue.save({ a: 1 });
    void queue.save({ b: 1 });
    const last = queue.save({ b: 2 });
    expect(sent).toEqual([{ a: 1, b: 0 }]);
    await finish();
    // The changes made meanwhile go out together, on top of the first one.
    expect(sent).toEqual([
      { a: 1, b: 0 },
      { a: 1, b: 2 },
    ]);
    await finish();
    await Promise.all([first, last]);
    expect(saved()).toEqual({ a: 1, b: 2 });
  });

  it("starts again after the queue is empty", async () => {
    const { queue, sent, finish } = backend();
    void queue.save({ a: 1 });
    await finish();
    void queue.save({ b: 3 });
    await finish();
    expect(sent.at(-1)).toEqual({ a: 1, b: 3 });
    expect(sent).toHaveLength(2);
  });

  it("goes back to what was saved after a refusal", async () => {
    const { queue, finish } = backend();
    void queue.save({ a: -1 });
    expect(queue.latest.a).toBe(-1);
    await finish();
    expect(queue.latest).toEqual({ a: 0, b: 0 });
  });

  it("does not send a refused change again with the next one", async () => {
    const { queue, sent, finish, saved } = backend();
    void queue.save({ a: -1 });
    const last = queue.save({ b: 1 });
    await finish();
    expect(sent[1]).toEqual({ a: 0, b: 1 });
    expect(queue.latest).toEqual({ a: 0, b: 1 });
    await finish();
    await last;
    expect(saved()).toEqual({ a: 0, b: 1 });
  });

  it("computes a change from the settings last asked for", async () => {
    const { queue, sent, finish, saved } = backend();
    const flip = (s: Settings) => ({ b: s.b === 0 ? 1 : 0 });
    void queue.save(flip);
    const last = queue.save(flip);
    await finish();
    await finish();
    await last;
    expect(sent.map((s) => s.b)).toEqual([1, 0]);
    expect(saved().b).toBe(0);
  });

  it("follows settings changed elsewhere, but not during a save", async () => {
    const { queue, finish } = backend();
    queue.received({ a: 5, b: 5 });
    expect(queue.latest).toEqual({ a: 5, b: 5 });
    void queue.save({ a: 6 });
    queue.received({ a: 0, b: 0 });
    expect(queue.latest).toEqual({ a: 6, b: 5 });
    await finish();
  });

  it("is usable again after a send that throws", async () => {
    let fail = true;
    const sent: Settings[] = [];
    const queue = new SaveQueue<Settings>(
      async (value) => {
        if (fail) throw new Error("no backend");
        sent.push(value);
      },
      () => ({ a: 0, b: 0 }),
    );
    await expect(queue.save({ a: 1 })).rejects.toThrow("no backend");
    fail = false;
    await queue.save({ b: 1 });
    expect(sent).toEqual([{ a: 0, b: 1 }]);
  });
});
