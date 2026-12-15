// Sealed calls of the remote control page (#227): the protocol of the linked phone (#220,
// `handoff/sealed.rs` and `handoff/lan.rs`), so the owner code never travels in clear on the
// local network. The page is plain HTTP, not a secure context: no WebCrypto there, hence
// `@noble/hashes` and `@noble/ciphers`.
//
// Built by `pnpm build:remote-crypto` into `sealed.js` (one IIFE, global `SeaglassSealed`),
// committed and included first by `page/script.rs`; CI checks the committed file is up to
// date. Edit this file, never `sealed.js`.

import { chacha20poly1305 } from "@noble/ciphers/chacha.js";
import { pbkdf2Async } from "@noble/hashes/pbkdf2.js";
import { sha256 } from "@noble/hashes/sha2.js";

const LABEL = "seaglass-lan-v1";
/** PBKDF2 rounds: `LAN_ROUNDS_RELEASE` in `handoff/sealed.rs`. */
export const ROUNDS = 100_000;
const NONCE_LEN = 12;

const utf8 = new TextEncoder();
const fromUtf8 = new TextDecoder();

function concat(a, b) {
  const out = new Uint8Array(a.length + b.length);
  out.set(a);
  out.set(b, a.length);
  return out;
}

export function toHex(bytes) {
  return Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
}

/** `null` unless `hex` is an even run of hexadecimal digits. */
export function fromHex(hex) {
  if (typeof hex !== "string" || hex.length % 2 || !/^[0-9a-f]*$/i.test(hex)) return null;
  return Uint8Array.from(hex.match(/../g) || [], (pair) => parseInt(pair, 16));
}

/**
 * Key of `code` (canonical: 12 characters, upper case, no dash) and its id, the `X-Jam-Lan`
 * header: the first 16 bytes of SHA-256("seaglass-lan-v1 id " ‖ key), in hexadecimal.
 * Asynchronous: PBKDF2 yields to the page every few milliseconds.
 */
export async function deriveKey(code, rounds = ROUNDS) {
  const key = await pbkdf2Async(sha256, utf8.encode(code), utf8.encode(LABEL), {
    c: rounds,
    dkLen: 32,
  });
  const id = toHex(sha256(concat(utf8.encode(`${LABEL} id `), key)).subarray(0, 16));
  return { key, id };
}

function randomNonce() {
  const nonce = new Uint8Array(NONCE_LEN);
  crypto.getRandomValues(nonce);
  return nonce;
}

/**
 * `request` = `{ at, path, code, body }` (`sealed::Request`): the packet to post (nonce ‖
 * ciphertext ‖ tag) and its nonce, which opens the answer. `nonce` is only given by tests.
 */
export function seal(key, request, nonce = randomNonce()) {
  const plain = utf8.encode(JSON.stringify(request));
  const aead = chacha20poly1305(key, nonce, utf8.encode(`${LABEL} request`));
  return { packet: concat(nonce, aead.encrypt(plain)), nonce };
}

/** The PC's answer `{ status, body }` to the request sealed with `nonce`; `null` if unreadable. */
export function open(key, nonce, packet) {
  if (!(packet instanceof Uint8Array) || packet.length < NONCE_LEN + 16) return null;
  const aad = concat(utf8.encode(`${LABEL} response `), nonce);
  try {
    const aead = chacha20poly1305(key, packet.subarray(0, NONCE_LEN), aad);
    const answer = JSON.parse(fromUtf8.decode(aead.decrypt(packet.subarray(NONCE_LEN))));
    if (typeof answer?.status !== "number" || typeof answer.body !== "string") return null;
    return answer;
  } catch {
    return null;
  }
}
