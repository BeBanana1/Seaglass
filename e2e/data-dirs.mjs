import { homedir } from "node:os";
import { join } from "node:path";

/** Data (SQLite) and WebView2 / log folders of a build on Windows, from its identifier: those of the
 *  test and demo builds, never the installed app's. */
export function dataDirs(identifier) {
  if (!/^dev\.seaglass\.(e2e|demo)$/.test(identifier)) {
    throw new Error(`${identifier}: not a test build`);
  }
  const roaming = process.env.APPDATA ?? join(homedir(), "AppData", "Roaming");
  const local = process.env.LOCALAPPDATA ?? join(homedir(), "AppData", "Local");
  return [join(roaming, identifier), join(local, identifier)];
}
