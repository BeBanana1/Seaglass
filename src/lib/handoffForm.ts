// Manual computer-linking input helpers (#202): single self-formatting code field
// (`XXXX-XXXX-XXXX`) and splitting pasted `address#code` / `address code` strings.

const CODE_LEN = 12;

/** Formats a remote owner code into uppercase 4-char groups (`XXXX-XXXX-XXXX`), capped at 12 chars. */
export function formatRemoteCode(raw: string): string {
  const clean = raw
    .replace(/[^a-zA-Z0-9]/g, "")
    .toUpperCase()
    .slice(0, CODE_LEN);
  return clean.match(/.{1,4}/g)?.join("-") ?? "";
}

/** Maps a caret position (measured via `raw.slice(0, caret)`) into the formatted `XXXX-XXXX-XXXX` string. */
export function codeCursorForIndex(rawBeforeCursor: string): number {
  const count = Math.min(rawBeforeCursor.replace(/[^a-zA-Z0-9]/g, "").length, CODE_LEN);
  if (count === 0) return 0;
  return count + Math.floor((count - 1) / 4);
}

function cleanHost(raw: string): string {
  return raw
    .trim()
    .replace(/^http:\/\//i, "")
    .replace(/\/+$/, "");
}

/** Splits a pasted `url#code` or `address code` string into `{ host, code }`, or `null` for plain field edits. */
export function splitPastedLink(raw: string): { host: string; code: string } | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  const hash = trimmed.indexOf("#");
  if (hash !== -1) {
    const host = cleanHost(trimmed.slice(0, hash));
    const code = formatRemoteCode(trimmed.slice(hash + 1));
    if (!host || !code) return null;
    return { host, code };
  }
  const space = trimmed.search(/\s/);
  if (space !== -1) {
    const host = cleanHost(trimmed.slice(0, space));
    const codeRaw = trimmed.slice(space + 1);
    const digits = codeRaw.replace(/[^a-zA-Z0-9]/g, "");
    if (!host || /\s/.test(host) || digits.length !== CODE_LEN) return null;
    return { host, code: formatRemoteCode(digits) };
  }
  return null;
}

/** Joins separate address and code inputs into the form expected by `link_computer`. */
export function joinLinkInput(host: string, code: string): string {
  return `${host.trim()}#${code.trim()}`;
}
