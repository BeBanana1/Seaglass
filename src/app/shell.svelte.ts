// State shared by the app's shell. `App.svelte` creates one per mount and passes it to the
// modules of `app/`: session, open panels, typing on Android, session restore.

import { commands, type SessionInfo } from "../lib/ipc";
import { queue } from "../lib/stores/queue.svelte";
import { playedFrom } from "../lib/playSource";
import { clearLikes } from "../lib/stores/likes.svelte";
import { clearLater } from "../lib/stores/later.svelte";
import { clearFeed } from "../lib/stores/feed.svelte";
import { clearFolders, closeFolderPicker } from "../lib/stores/folders.svelte";
import { clearLibrary } from "../lib/stores/library.svelte";
import { clearLibraryCounts } from "../lib/stores/libraryCounts.svelte";
import { blindTest } from "../lib/stores/blindTest.svelte";
import { closeCover } from "../lib/stores/coverView.svelte";
import { closeJamDialog } from "../lib/stores/jam.svelte";
import { closeMenu } from "../lib/stores/menu.svelte";
import { closePalette } from "../lib/stores/palette.svelte";
import { closePlaylistPicker } from "../lib/stores/playlistPicker.svelte";
import { selection } from "../lib/stores/selection.svelte";
import { closeTrackInfo } from "../lib/stores/trackInfo.svelte";
import { clearHome, showHomeCopy, type HomeCopy } from "../lib/stores/home.svelte";
import { clearSearchCache } from "../views/Search.svelte";
import { remoteControl, selectPhone } from "../lib/stores/remoteControl.svelte";
import { pushToast } from "../lib/stores/toasts.svelte";
import { hideWhatsNew } from "../lib/stores/whatsNew.svelte";
import { t } from "../lib/i18n.svelte";
import { current, go, replace, resetNav } from "../lib/stores/nav.svelte";
import { reloadAccountSettings } from "../lib/stores/ui.svelte";
import { Typing } from "./typing.svelte";

/** Clears all per-account frontend stores and view caches on sign-out or session loss. */
export function clearSessionStores() {
  if (remoteControl.isComputer) void selectPhone();
  clearLikes();
  clearLater();
  clearFeed();
  clearFolders();
  clearLibrary();
  clearLibraryCounts();
  clearHome();
  clearSearchCache();
  blindTest.pool = null;
}

const readAccountSettings = () =>
  reloadAccountSettings().catch((e) => console.warn("interface settings", e));

export class Shell {
  /** Session the backend answered with. What only asks whether to show the app reads `signedIn`. */
  session = $state<SessionInfo | null>(null);
  /** Opened on the copies kept on disk, before the stored session is restored (#310). */
  resuming = $state(false);
  readonly signedIn = $derived(this.session !== null || this.resuming);
  ready = $state(false);
  queueOpen = $state(false);
  nowPlayingOpen = $state(false);
  /** Driving mode (gitea#193, Android): full screen above everything else. */
  driveOpen = $state(false);
  /** "Now playing" opened from the Android notification (gitea#240): the page below is any page.
   *  Cleared by `App.svelte` as soon as the view closes, whatever closes it. */
  nowPlayingFromOutside = false;
  /** Android: hides the mini player and the navigation while typing. */
  readonly typing = new Typing();

  // Saved session not restored because of a passing error (no network yet when launched
  // with Windows, TIDAL outage): the refresh token is kept, so it retries instead of asking
  // to sign in again (gitea#252).
  restoreError = $state<string | null>(null);
  #restoreTimer: ReturnType<typeof setTimeout> | undefined;
  #restoreDelay = 5_000;
  /** Changes at each sign-in and sign-out: the answer of a restore asked before is worth nothing. */
  #account = 0;
  /** Sign-out asked for, not answered yet: a second click adds nothing (#460). */
  #leaving = false;

  /** At launch: on the copy of the home if there is one, the session following in the background
   *  (#310), otherwise once the session is restored. */
  start = async (copy: HomeCopy | null) => {
    if (copy) {
      showHomeCopy(copy);
      this.resuming = true;
      void this.restoreSession();
    } else {
      await this.restoreSession();
    }
    this.ready = true;
  };

  restoreSession = async () => {
    clearTimeout(this.#restoreTimer);
    const account = this.#account;
    try {
      const restored = await commands.authStatus();
      // Closed in the middle of a sign-in, the app only clears what the former account left now: read
      // before the page opens, as in `signIn`.
      if (restored && account === this.#account) await readAccountSettings();
      if (account !== this.#account) return;
      this.restoreError = null;
      this.#restoreDelay = 5_000;
      if (restored) {
        this.session = restored;
        this.resuming = false;
      } else if (this.resuming) {
        this.loseSession();
      }
    } catch (e) {
      if (account !== this.#account) return;
      this.restoreError = String(e);
      this.#restoreTimer = setTimeout(() => void this.restoreSession(), this.#restoreDelay);
      this.#restoreDelay = Math.min(this.#restoreDelay * 2, 60_000);
    }
  };

  /** What a restore in progress answers does not count anymore. */
  #dropRestore() {
    this.#account++;
    clearTimeout(this.#restoreTimer);
  }

  #changeAccount(session: SessionInfo | null) {
    this.#dropRestore();
    this.restoreError = null;
    this.resuming = false;
    this.session = session;
  }

  /** The page opens on this account's settings, not on what another one left (#408). */
  signIn = async (s: SessionInfo) => {
    this.#dropRestore();
    await readAccountSettings();
    this.#changeAccount(s);
  };

  /** TIDAL refused the stored session: sign-in needed (gitea#259). */
  loseSession = () => {
    if (!this.signedIn) return;
    this.endSession();
    pushToast({ level: "error", message: t.views.login.sessionLost });
  };

  logout = async () => {
    if (this.#leaving) return;
    this.#leaving = true;
    // Before the answer: a restore finding no session meanwhile is not a session lost (#310).
    this.#dropRestore();
    try {
      await commands.logout();
      this.endSession();
    } catch (e) {
      pushToast({ level: "error", message: String(e) });
      if (this.resuming) void this.restoreSession();
    } finally {
      this.#leaving = false;
    }
  };

  /** Signed out or session lost: no panel of the account stays above the sign-in (#271). */
  endSession = () => {
    this.#changeAccount(null);
    this.nowPlayingOpen = false;
    this.nowPlayingFromOutside = false;
    this.queueOpen = false;
    this.driveOpen = false;
    closeMenu();
    closePlaylistPicker();
    closeFolderPicker();
    closeTrackInfo();
    closeCover();
    closeJamDialog();
    hideWhatsNew();
    closePalette();
    selection.clear();
    resetNav();
    clearSessionStores();
  };

  /** The app's name in the header (#484): the Home entry of the sidebar. Signed out, there is only
   *  the sign-in page to lead back to, with nothing to go back to from there. */
  goHome = () => {
    if (this.signedIn) replace({ name: "home" });
    else resetNav();
  };

  // Opened from the notification, "Now playing" closes onto the page the track plays from
  // (gitea#240), on top of the page that was there: Back returns to it afterwards.
  closeNowPlaying = () => {
    this.nowPlayingOpen = false;
    if (!this.nowPlayingFromOutside) return;
    this.nowPlayingFromOutside = false;
    const route = playedFrom(queue.view.source)?.route;
    if (route && JSON.stringify(route) !== JSON.stringify(current())) go(route);
  };
}
