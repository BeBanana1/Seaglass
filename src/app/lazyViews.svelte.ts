// Views opened rarely (#544): their code stays out of the main bundle. It is fetched once the app is
// idle after launch, so that opening one does not wait for it, or at once if it is opened before.
// Their styles are not split: they have to stay before the themes' (docs/themes.md, "Cascade").

import type { Component } from "svelte";
import { pushToast } from "../lib/stores/toasts.svelte";

// Any props: each view keeps its own type, checked where `App.svelte` mounts it.
type AnyView = Component<any>;

class LazyView<V extends AnyView> {
  #component = $state.raw<V | null>(null);
  #loading: Promise<void> | null = null;
  #fetch: () => Promise<{ default: V }>;

  constructor(fetch: () => Promise<{ default: V }>) {
    this.#fetch = fetch;
  }

  /** The view, or `null` while it is fetched: reading it is enough to ask for it. */
  get component(): V | null {
    if (!this.#component) void this.load();
    return this.#component;
  }

  load(): Promise<void> {
    this.#loading ??= this.#fetch().then(
      (module) => {
        if (import.meta.env.DEV) keepThemesLast();
        this.#component = module.default;
      },
      (e) => {
        // Asked for again the next time it is opened.
        this.#loading = null;
        pushToast({ level: "error", message: String(e) });
      },
    );
    return this.#loading;
  }
}

/** Dev server only: it adds the styles of a module when the module runs, so after the themes, which
 *  have to win at equal specificity. The build keeps the order by itself (`vite.config.ts`). */
function keepThemesLast() {
  for (const style of document.querySelectorAll<HTMLStyleElement>("style[data-vite-dev-id]")) {
    if (/\/src\/(app|controls|themes\/[^/]+)\.css$/.test(style.dataset.viteDevId ?? "")) {
      document.head.append(style);
    }
  }
}

export const lazyViews = {
  settings: new LazyView(() => import("../views/Settings.svelte")),
  recap: new LazyView(() => import("../views/Recap.svelte")),
  blindTest: new LazyView(() => import("../views/BlindTest.svelte")),
  import: new LazyView(() => import("../views/Import.svelte")),
  drive: new LazyView(() => import("../views/Drive.svelte")),
};

export async function loadLazyViews() {
  await Promise.all(Object.values(lazyViews).map((view) => view.load()));
}

/** Once nothing else is going on. WebKit (macOS, Linux) has no `requestIdleCallback`. */
export function loadLazyViewsWhenIdle() {
  if ("requestIdleCallback" in window) {
    requestIdleCallback(() => void loadLazyViews(), { timeout: 5000 });
  } else {
    setTimeout(() => void loadLazyViews(), 2000);
  }
}
