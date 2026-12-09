// The remote page's sealing (#227), as shipped: the committed `sealed.js` gives the same bytes
// as the app's Rust side (`lan_sealing_matches_the_remote_page` in `handoff/sealed.rs`).
import { describe, expect, it } from "vitest";
import bundle from "../../src-tauri/src/jam/remote/page/crypto/sealed.js?raw";

type Answer = { status: number; body: string };
type Sealed = {
  ROUNDS: number;
  toHex(bytes: Uint8Array): string;
  fromHex(hex: string): Uint8Array | null;
  deriveKey(code: string): Promise<{ key: Uint8Array; id: string }>;
  seal(
    key: Uint8Array,
    request: object,
    nonce?: Uint8Array,
  ): { packet: Uint8Array; nonce: Uint8Array };
  open(key: Uint8Array, nonce: Uint8Array, packet: Uint8Array): Answer | null;
};

const sealed = new Function(`${bundle}; return SeaglassSealed;`)() as Sealed;

const CODE = "AB23CDEF45GH";
const REQUEST =
  "0102030405060708090a0b0cff063e55a81a34f80b61d329761fd5570911325ce721703ef865c7665def0bbdbe166e66d1a7345e24896d1772b89e2235d3e460322afb443a1068544cd72f69d51d20279b756c6a36aaa39b3207ee395545bd77d4de066112";
const RESPONSE =
  "0d0e0f101112131415161718eea040bbf61d66961ad25eab1b6eeaa9b17d78e357f34040fc1cab997843896557b78ad6f02bc2d61e5c6b82477b467a711329b4a8";

describe("remote page sealing", () => {
  it("matches the app's key, request and response bytes", async () => {
    expect(sealed.ROUNDS).toBe(100_000);
    const { key, id } = await sealed.deriveKey(CODE);
    expect(id).toBe("0ca9312854957af14d6a2401daaf380e");
    const nonce = Uint8Array.from({ length: 12 }, (_, i) => i + 1);
    const request = { at: 1_767_225_600_000, path: "/api/join", code: CODE, body: "{}" };
    expect(sealed.toHex(sealed.seal(key, request, nonce).packet)).toBe(REQUEST);
    const answer = sealed.fromHex(RESPONSE)!;
    expect(sealed.open(key, nonce, answer)).toEqual({ status: 200, body: '{"ok":true}' });
    // Bound to its request, and refused once modified.
    expect(sealed.open(key, new Uint8Array(12), answer)).toBeNull();
    const tampered = answer.slice();
    tampered[20] ^= 1;
    expect(sealed.open(key, nonce, tampered)).toBeNull();
  });

  it("draws a fresh nonce per request", async () => {
    const { key } = await sealed.deriveKey(CODE);
    const a = sealed.seal(key, { at: 1, path: "/api/join", code: CODE, body: "{}" });
    const b = sealed.seal(key, { at: 1, path: "/api/join", code: CODE, body: "{}" });
    expect(sealed.toHex(a.nonce)).not.toBe(sealed.toHex(b.nonce));
  });
});
