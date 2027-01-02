// Interface animations (gitea#351).

import type { Motion } from "./ipc";

/** Reduced animations: requested by the setting, or by the system if it follows it. */
export function motionReduced(motion: Motion, system: boolean): boolean {
  return motion === "reduced" || (motion === "system" && system);
}

/** For a scroll made by the app: the stylesheet's rule on reduced animations does not reach it (#540). */
export function scrollBehavior(): ScrollBehavior {
  return document.documentElement.dataset.motion === "reduced" ? "instant" : "smooth";
}
