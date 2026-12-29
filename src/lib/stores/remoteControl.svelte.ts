// Mirror of the linked computer's playback state (#176). No business logic here:
// the Rust backend manages the LAN connection, SSE stream and commands.

import { untrack } from "svelte";
import {
  commands,
  events,
  type GuestTrack,
  type RemoteAction,
  type RemoteConnection,
  type RemoteControlSnapshot,
  type RemoteView,
  type Track,
} from "../ipc";
import { platform } from "../platform.svelte";
import { clockPosition, clockSample, type PositionClock } from "../positionClock";
import { guestToTrack } from "../remoteTrack";
import { followRate } from "./player.svelte";
import { pushToast } from "./toasts.svelte";

const initial: RemoteControlSnapshot = {
  target: "phone",
  connection: "disconnected",
  error: null,
  host: null,
  view: null,
};

class RemoteControlStore {
  snapshot = $state.raw<RemoteControlSnapshot>(initial);
  view = $state.raw<RemoteView | null>(null);
  isComputer = $state(false);
  connection = $state<RemoteConnection>("disconnected");
  error = $state<string | null>(null);
  host = $state<string | null>(null);
  currentTrack = $state.raw<Track | null>(null);
  manualTracks = $state.raw<Track[]>([]);
  upcomingTracks = $state.raw<Track[]>([]);
  playing = $state(false);
  advancing = $state(false);
  clock: PositionClock | null = null;
}

export const remoteControl = new RemoteControlStore();

let prevNow: GuestTrack | null = null;
let prevManual: GuestTrack[] = [];
let prevUpcoming: GuestTrack[] = [];

function sameGuestTrack(a: GuestTrack | null, b: GuestTrack | null): boolean {
  if (a === b) return true;
  if (!a || !b) return false;
  if (
    a.id !== b.id ||
    a.title !== b.title ||
    a.artists !== b.artists ||
    a.album !== b.album ||
    a.cover !== b.cover ||
    (a.coverLarge ?? null) !== (b.coverLarge ?? null) ||
    a.duration !== b.duration ||
    (a.by ?? null) !== (b.by ?? null) ||
    (a.batch ?? null) !== (b.batch ?? null) ||
    (a.albumId ?? null) !== (b.albumId ?? null)
  ) {
    return false;
  }
  const ar = a.artistRefs ?? [];
  const br = b.artistRefs ?? [];
  if (ar.length !== br.length) return false;
  for (let i = 0; i < ar.length; i++) {
    if (ar[i].id !== br[i].id || ar[i].name !== br[i].name) return false;
  }
  return true;
}

function sameGuestTrackList(a: GuestTrack[], b: GuestTrack[]): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    if (!sameGuestTrack(a[i], b[i])) return false;
  }
  return true;
}

function apply(s: RemoteControlSnapshot) {
  remoteControl.snapshot = s;
  remoteControl.isComputer = s.target === "computer";
  remoteControl.connection = s.connection;
  remoteControl.error = s.error;
  remoteControl.host = s.host;
  remoteControl.view = s.view;

  const v = s.target === "computer" ? s.view : null;
  const nextNow = v?.now ?? null;
  if (!sameGuestTrack(nextNow, prevNow)) {
    prevNow = nextNow;
    remoteControl.currentTrack = nextNow ? guestToTrack(nextNow) : null;
  }
  const nextManual = v ? v.manual : [];
  if (!sameGuestTrackList(nextManual, prevManual)) {
    prevManual = nextManual;
    remoteControl.manualTracks = nextManual.map(guestToTrack);
  }
  const nextUpcoming = v ? v.upcoming : [];
  if (!sameGuestTrackList(nextUpcoming, prevUpcoming)) {
    prevUpcoming = nextUpcoming;
    remoteControl.upcomingTracks = nextUpcoming.map(guestToTrack);
  }

  remoteControl.playing = !!v?.now && !v.paused && s.connection === "connected";
  remoteControl.advancing = !!v?.now && !v.paused && !v.loading && s.connection === "connected";
  remoteControl.clock = v
    ? clockSample(
        remoteControl.clock,
        {
          pos: v.position,
          running: remoteControl.advancing,
          key: v.now?.id ?? null,
        },
        performance.now(),
      )
    : null;
}

const page = $state({ visible: typeof document === "undefined" || !document.hidden });
if (typeof document !== "undefined") {
  document.addEventListener("visibilitychange", () => {
    page.visible = !document.hidden;
    if (page.visible) {
      // Drop stale position extrapolation until the resumed SSE connection delivers a fresh state.
      remoteControl.clock = null;
      remoteControl.advancing = false;
    }
    if (platform.mobile) {
      void commands.setRemoteVisible(page.visible).catch(() => {});
    }
  });
}

export async function initRemoteControl() {
  if (!platform.mobile) return;
  // A new page (the app reopened after a swipe from recents) starts visible without any
  // `visibilitychange`, while Rust still holds the old page's "hidden" (#276).
  await events.onRemoteControlState(apply);
  await commands.setRemoteVisible(page.visible).catch(() => {});
  apply(await commands.remoteControlState());
}

export async function selectPhone(): Promise<boolean> {
  try {
    apply(await commands.setPlaybackTarget("phone"));
    return true;
  } catch (e) {
    pushToast({ level: "error", message: String(e) });
    return false;
  }
}

export async function selectComputer(): Promise<boolean> {
  try {
    apply(await commands.setPlaybackTarget("computer"));
    return true;
  } catch (e) {
    pushToast({ level: "error", message: String(e) });
    return false;
  }
}

export async function sendRemote(action: RemoteAction): Promise<boolean> {
  try {
    await commands.remoteControlAction(action);
    return true;
  } catch (e) {
    pushToast({ level: "error", message: String(e) });
    return false;
  }
}

/** Next and Previous, for whatever plays: this device, or the linked computer it controls. A refusal
 *  is told by a toast. */
export async function skipNext(): Promise<void> {
  if (remoteControl.isComputer) await sendRemote({ kind: "next" });
  else await locally(commands.next());
}

export async function skipPrevious(): Promise<void> {
  if (remoteControl.isComputer) await sendRemote({ kind: "previous" });
  else await locally(commands.previous());
}

async function locally(command: Promise<unknown>) {
  try {
    await command;
  } catch (e) {
    pushToast({ level: "error", message: String(e) });
  }
}

export function estimatedRemotePosition(now: number): number {
  const v = remoteControl.view;
  if (!v) return 0;
  const pos = remoteControl.clock ? clockPosition(remoteControl.clock, now) : v.position;
  return Math.min(pos, v.duration || Infinity);
}

/** Follows the remote computer's interpolated position while advancing and visible. */
export function followRemotePosition(
  cb: (position: number) => void,
  hz = 4,
): (() => void) | undefined {
  void remoteControl.view;
  const visible = page.visible;
  const position = estimatedRemotePosition(performance.now());
  untrack(() => cb(position));
  if (!remoteControl.advancing || !visible) return;
  const rate = followRate(hz, platform.mobile);
  const timer = setInterval(() => cb(estimatedRemotePosition(performance.now())), 1000 / rate);
  return () => clearInterval(timer);
}
