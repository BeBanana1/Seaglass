// Android: typing with the on-screen keyboard. The mini player and the navigation are hidden
// meanwhile, as in native apps; otherwise they would take the place of the results above the
// keyboard (gitea#151).
//
// Two facts, because neither says it alone: Back closes the keyboard and leaves the focus in the
// field (#325), and the height only changes once the keyboard has moved, after the focus left.

declare global {
  interface Window {
    /** Called by `KeyboardInset.kt` on every change of the keyboard's height (CSS pixels). */
    __seaglassKeyboard?: (height: number) => void;
  }
}

export class Typing {
  /** A text field has the focus. */
  focused = $state(false);
  /** Height of the on-screen keyboard: 0 when it is closed, floating, or a hardware one is used. */
  keyboard = $state(0);

  get active(): boolean {
    return this.focused && this.keyboard > 0;
  }
}

export function initKeyboard(typing: Typing) {
  window.__seaglassKeyboard = (height) => {
    typing.keyboard = height;
  };
}
