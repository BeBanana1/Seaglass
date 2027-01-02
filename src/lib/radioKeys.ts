// Keyboard of a radio group, for any element with `role="radio"` inside (#545): a single stop for the
// Tab key, then the arrows. They move the focus without choosing (Space or Enter does): applying an
// output device, a zoom or a theme on the way to another one costs too much.

/** Where a key leads from the radio `from` of `count`; `null`: not a key of the group. */
export function radioTarget(key: string, from: number, count: number): number | null {
  if (count === 0) return null;
  switch (key) {
    case "ArrowRight":
    case "ArrowDown":
      return (from + 1) % count;
    case "ArrowLeft":
    case "ArrowUp":
      return (from - 1 + count) % count;
    case "Home":
      return 0;
    case "End":
      return count - 1;
    default:
      return null;
  }
}

export interface RadioState {
  checked: boolean;
  disabled: boolean;
  focused: boolean;
}

/** The radio the Tab key stops on: the one in focus, otherwise the one chosen, otherwise the first
 *  that can be (a free accent color is none of them). `-1`: all disabled. */
export function radioStop(radios: readonly RadioState[]): number {
  const find = (wanted: (r: RadioState) => boolean) =>
    radios.findIndex((r) => !r.disabled && wanted(r));
  const focused = find((r) => r.focused);
  if (focused >= 0) return focused;
  const checked = find((r) => r.checked);
  return checked >= 0 ? checked : find(() => true);
}

/** Attachment for the `role="radiogroup"` element: `{@attach radioKeys}`. */
export function radioKeys(group: HTMLElement): () => void {
  const radios = () => [...group.querySelectorAll<HTMLButtonElement>('[role="radio"]')];

  function refresh() {
    const all = radios();
    const stop = radioStop(
      all.map((r) => ({
        checked: r.getAttribute("aria-checked") === "true",
        disabled: r.disabled,
        focused: r === document.activeElement,
      })),
    );
    all.forEach((r, i) => (r.tabIndex = i === stop ? 0 : -1));
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.ctrlKey || e.altKey || e.metaKey || e.shiftKey) return;
    const enabled = radios().filter((r) => !r.disabled);
    const from = enabled.indexOf(e.target as HTMLButtonElement);
    if (from < 0) return;
    const to = radioTarget(e.key, from, enabled.length);
    if (to === null) return;
    e.preventDefault();
    enabled[to].focus();
  }

  // The choice, or the list itself (output devices), may change from elsewhere.
  const observer = new MutationObserver(refresh);
  observer.observe(group, {
    childList: true,
    subtree: true,
    attributeFilter: ["aria-checked", "disabled"],
  });
  group.addEventListener("keydown", onKeydown);
  group.addEventListener("focusin", refresh);
  // `activeElement` is not the next one yet; the group itself may be gone by then.
  const onFocusout = () => queueMicrotask(() => group.isConnected && refresh());
  group.addEventListener("focusout", onFocusout);
  refresh();

  return () => {
    observer.disconnect();
    group.removeEventListener("keydown", onKeydown);
    group.removeEventListener("focusin", refresh);
    group.removeEventListener("focusout", onFocusout);
  };
}
