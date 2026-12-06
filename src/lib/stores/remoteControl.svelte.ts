// Mirror of the linked computer's playback state (#176). No business logic here:
// the Rust backend manages the LAN connection, SSE stream and commands.

import { untrack } from "svelte";
import {
  commands,
  events,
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

let prevNowJson = "";
let prevManualJson = "";
let prevUpcomingJson = "";

function apply(s: RemoteControlSnapshot) {
  remoteControl.snapshot = s;
  remoteControl.isComputer = s.target === "computer";
  remoteControl.connection = s.connection;
  remoteControl.error = s.error;
  remoteControl.host = s.host;
  remoteControl.view = s.view;

  const v = s.target === "computer" ? s.view : null;
  const nowJson = v?.now ? JSON.stringify(v.now) : "";
  if (nowJson !== prevNowJson) {
    prevNowJson = nowJson;
    remoteControl.currentTrack = v?.now ? guestToTrack(v.now) : null;
  }
  const manualJson = v ? JSON.stringify(v.manual) : "";
  if (manualJson !== prevManualJson) {
    prevManualJson = manualJson;
    remoteControl.manualTracks = v ? v.manual.map(guestToTrack) : [];
  }
  const upcomingJson = v ? JSON.stringify(v.upcoming) : "";
  if (upcomingJson !== prevUpcomingJson) {
    prevUpcomingJson = upcomingJson;
    remoteControl.upcomingTracks = v ? v.upcoming.map(guestToTrack) : [];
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
    if (platform.mobile && remoteControl.isComputer) {
      void commands.setRemoteVisible(page.visible);
    }
  });
}

export async function initRemoteControl() {
  if (!platform.mobile) return;
  await events.onRemoteControlState(apply);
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

export async function sendRemote(action: RemoteAction): Promise<void> {
  try {
    await commands.remoteControlAction(action);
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
