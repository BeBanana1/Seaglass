// WebView2's WebDriver (`msedgedriver.exe`), fetched from Microsoft for the exact version of the
// installed WebView2 runtime: a driver of another major version refuses it. Kept in
// `e2e/.driver/<version>/` (gitignored), fetched again only when the runtime updates.
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

/** Longest download of the driver (about 10 MB), body included. */
const DOWNLOAD_TIMEOUT_MS = 120_000;
/** Microsoft's WebView2 runtime client id in EdgeUpdate. */
const RUNTIME = "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
const KEYS = [
  `HKLM\\SOFTWARE\\WOW6432Node\\Microsoft\\EdgeUpdate\\Clients\\${RUNTIME}`,
  `HKCU\\SOFTWARE\\Microsoft\\EdgeUpdate\\Clients\\${RUNTIME}`,
];

function verifyDriverSignature(exe) {
  if (process.platform !== "win32") return;
  const script =
    "$sig = Get-AuthenticodeSignature -LiteralPath $env:DRIVER_EXE; " +
    // The organization itself (#271), not any subject that contains "Microsoft".
    "if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notmatch '(^|, )O=Microsoft Corporation(,|$)') { " +
    'throw "Invalid Authenticode signature on $env:DRIVER_EXE ($($sig.Status))" }';
  execFileSync("powershell", ["-NoProfile", "-NonInteractive", "-Command", script], {
    env: { ...process.env, DRIVER_EXE: exe },
    stdio: "pipe",
  });
}

export function webview2Version() {
  for (const key of KEYS) {
    try {
      const out = execFileSync("reg", ["query", key, "/v", "pv"], { encoding: "utf8" });
      const version = /pv\s+REG_SZ\s+([\d.]+)/.exec(out)?.[1];
      if (version && version !== "0.0.0.0") return version;
    } catch {
      // Key absent: try the next one.
    }
  }
  throw new Error("WebView2 runtime not found in the registry");
}

/** Path of `msedgedriver.exe` matching the runtime, downloaded if needed. */
export async function edgeDriver() {
  const version = webview2Version();
  const dir = join(import.meta.dirname, ".driver", version);
  const exe = join(dir, "msedgedriver.exe");
  if (existsSync(exe)) {
    verifyDriverSignature(exe);
    return exe;
  }
  mkdirSync(dir, { recursive: true });
  const url = `https://msedgedriver.microsoft.com/${version}/edgedriver_win64.zip`;
  console.log(`fetching msedgedriver ${version}`);
  const resp = await fetch(url, { signal: AbortSignal.timeout(DOWNLOAD_TIMEOUT_MS) });
  if (!resp.ok) throw new Error(`msedgedriver ${version}: HTTP ${resp.status}`);
  const zip = join(dir, "edgedriver.zip");
  writeFileSync(zip, Buffer.from(await resp.arrayBuffer()));
  // Windows' own bsdtar reads zip archives (a GNU tar earlier in PATH, Git's, does not).
  const tar = join(process.env.SystemRoot ?? "C:\\Windows", "System32", "tar.exe");
  execFileSync(tar, ["-xf", zip, "-C", dir]);
  if (!existsSync(exe)) throw new Error(`msedgedriver.exe missing from ${url}`);
  try {
    verifyDriverSignature(exe);
  } catch (err) {
    rmSync(exe, { force: true });
    throw err;
  }
  return exe;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  console.log(await edgeDriver());
}
