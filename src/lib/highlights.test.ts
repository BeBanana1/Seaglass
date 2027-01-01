// Highlights shown after an update (#515): the names only the UI knows. Their format, lengths and
// platforms are checked in Rust (`commands/whats_new.rs`).

import { describe, expect, it, vi } from "vitest";
import { ACTIONS, runAction, setActionContext } from "./actions";
import { ICON_NAMES } from "./icons";
import { whatsNew } from "./stores/whatsNew.svelte";

interface Entry {
  icon?: string;
  action?: string;
}

const pending = import.meta.glob<Entry>("../../changes/highlights/*.json", {
  eager: true,
  import: "default",
});
const released = import.meta.glob<{ version: string; highlights: Entry[] }[]>(
  "../../src-tauri/highlights.json",
  { eager: true, import: "default" },
);

const entries: [string, Entry][] = [
  ...Object.entries(pending),
  ...Object.values(released)
    .flat()
    .flatMap((r) => r.highlights.map((h, i): [string, Entry] => [`${r.version} #${i + 1}`, h])),
];

describe("highlights (#515)", () => {
  it("are read from where the app and release:prepare keep them", () => {
    expect(Object.keys(released)).toHaveLength(1);
  });

  it("name icons and actions that exist", () => {
    const icons = new Set<string>(ICON_NAMES);
    const actions = new Set(ACTIONS.map((a) => a.id));
    for (const [at, { icon, action }] of entries) {
      if (icon !== undefined) expect(icons.has(icon), `${at}: icon ${icon}`).toBe(true);
      if (action !== undefined) expect(actions.has(action), `${at}: action ${action}`).toBe(true);
    }
  });

  it("open from the command palette over 'Now playing', which would hide them", () => {
    const closeNowPlaying = vi.fn();
    const nothing = () => {};
    setActionContext({
      loggedIn: () => true,
      openNowPlaying: nothing,
      closeNowPlaying,
      toggleQueue: nothing,
    });
    runAction("go.whatsNew");
    expect(closeNowPlaying, "nothing to show").not.toHaveBeenCalled();
    whatsNew.latest = [
      { title: "Pins", text: "", icon: "pin", theme: null, action: null, button: null },
    ];
    runAction("go.whatsNew");
    expect(closeNowPlaying).toHaveBeenCalledOnce();
    expect(whatsNew.open).toBe(true);
  });
});
