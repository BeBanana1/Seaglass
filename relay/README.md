# Jam relay

Makes a Seaglass Jam reachable from the Internet (gitea#25, step 3a): guests do not need to be on the same Wi-Fi as the host, everyone stays on their mobile data.

- The host's app connects over WebSocket to `/host` (outgoing connection: no port to open on the host's side, works behind a mobile network).
- Guests open `https://<relay>/j/<id>/#<code>` (QR code). The page is the local Jam's (`src-tauri/src/jam/page/`, embedded at build time).
- Device tunnels (gitea#430): a PC connects to `/device` (same key) and its linked phone calls it through `POST /d/<id>`, for playback handoff and listening history. Bodies are end-to-end encrypted by both devices: the relay cannot read them. Details in `docs/jam.md`.
- Their calls (`join`, `search`, `add`, `add-album`, `remove`, `pause`, `blind-answer`, `volume`, `skip`, `lyrics`, `state`) are forwarded to the host, which alone talks to TIDAL and to the player. The relay serves the state stream (`api/events`) itself, from the last state pushed by the host.
- The relay only sees Jam metadata (track/album titles, guest first names, lyrics, blind test choices/answers, volume/skip actions, and the Jam code): never a TIDAL token, stream URL or audio.

Protocol: `src/protocol.rs`.

## Security and limits

- **Build key** (`SEAGLASS_RELAY_KEY`, `Authorization: Bearer …` header on `/host` and `/device`): the same value in the app's `.env`. It keeps out bots scanning the Internet. It is not a secret: anyone can extract it from a distributed app. Protection comes from the limits below.
- 128-bit Jam identifier in the link, access code checked by the host (and by the relay for the state stream, 10 failed attempts per address; fail-closed once `MAX_FAILING_ADDRESSES = 10_000` is reached).
- At most 20 open Jams (`RELAY_MAX_JAMS`), of which 3 for the same host address (`RELAY_MAX_JAMS_PER_ADDRESS`), 10 creations per address per hour, 12 h lifetime, 30 min for the host to come back after a drop or a screen-off pause (same address, same QR code). A host that stops its Jam says so (`close`), and it ends at once. Resuming uses the Jam's secret, even if the relay still believes the old connection is open: a phone that switches networks comes back before the relay has noticed the drop. A resume from another address counts there, and is refused if that address is full (the Jam stays open meanwhile). The access code is 1 to 32 ASCII letters and digits (`invalid code` otherwise).
- WebSocket handshake limits on `/host` and `/device`: 30 upgrades per minute per address (`429`), at most 32 connections waiting for their `Hello`, 4 per address (`503`), and a 5 s `Hello` timeout. A `Hello` is 32 KiB at most.
- 300 calls per minute per address across guest calls and `api/events` (several guests on mobile data often share an address), 10 wrong codes per quarter hour per address for a Jam, 2 KiB bodies, 5–20 s body read timeout (`408 timeout`), 64 open pages per Jam, 32 of them per address (192 in all, 48 per address), 256 KiB host messages, 64 KiB states (longer ones are ignored), 4 MiB of answers being sent, 1 MiB per address (`503 busy`), host answer awaited for 15 s.
- Address and headers of any request: 16 KiB in all (`431` beyond, connection closed). For a guest call, a name of 32 bytes at most (`404`) and a code of 64 (`401 code`). Both are passed on to the host, whose app closes the connection on a message over 256 KiB: up to 0.2.5, one guest with a huge `X-Jam-Code` cut the Jam for everyone.
- Device tunnels (`/device` and `/d/<id>`): at most 200 active devices and 3 per address, 120 calls per minute per address, 6 MiB request bodies with required `Content-Length` (`411` otherwise), 6 MiB of them in memory per device and per phone address (out of a 12 MiB shared budget, counted as the bytes arrive), 12 MiB of answers being sent, 6 MiB per address, 4 MiB PC WebSocket messages, 16 pending calls per device, 30 s answer timeout (the wait for room in the PC's queue included). A PC coming back from another address counts there. A packet is base64: anything JSON would escape gets `400 body`.
- A PC's connection is closed, and the PC comes back within a second, when its phone stops waiting while an answer is being read, after 30 s of reading without a complete answer, on a binary message, on too many control frames for its age, and after a message over 32 KiB: 10 s after the last call for the first two such connections, and for the others once the calls already sent are answered, a new one getting `404 offline` (30 s at most, since 0.2.10; the first two become like the others after 2 min; a WebSocket keeps the memory of its largest message until it closes).
- Per-address rates (creations, upgrades, calls) are a GCRA since 0.2.2 (#270, `limits::Rate`): up to the full count at once, then one more every window / count (every 200 ms for 300 a minute). The counts above are long-run rates: a single window can see up to almost twice the count (the burst, then the refill), where the sliding window before it allowed exactly the count; the open-Jam caps still bound creations. One timestamp per address, at most 50 000 addresses: a full table is pruned on the spot (at most once a second) before a new address is refused.
- WebSocket frames are capped like messages (256 KiB from a host, 4 MiB from a PC), and a ping that cannot be sent within 20 s closes the session (#270).
- "Address" means an IPv4 address or an IPv6 /64 network. A body is only read once its call has passed the rate limit and found its Jam or device; a PC's connection is only read while its phone awaits an answer, 4 at a time and one per address (the container has 128 MiB).
- A connection whose client takes nothing of what is sent to it for 20 s is cut, and the system's buffers are bounded to 256 KiB each way.
- Read-only container, no capabilities, non-root user, 128 MB of memory without swap, 64 processes, and an `init` as PID 1 so that `docker stop` ends the relay at once (#270). Refusals sent to a host are in English since 0.2.2 (`relay full`, `too many Jams open from this address`, `too many Jams created from this address`, `Jam expired`): the app translates the ones it knows.

## Deployment (server, Docker, behind Caddy)

Example with `jam.example.org`: replace it with your own domain name.

1. **DNS**: `jam.example.org` to the server (A or CNAME record).
2. **`relay/.env`** (copy of `.env.example`):
   - `RELAY_PUBLIC_URL=https://jam.example.org` (required), the same address as `SEAGLASS_RELAY_BASE_URL` in the app's `.env`;
   - `SEAGLASS_RELAY_KEY`: `openssl rand -hex 32`, the same value in the app's `.env`.
3. **Port**: Caddy runs with `network_mode: host`, it reaches the relay at `127.0.0.1:47880` (`RELAY_PORT` in `relay/.env` if that port is taken: `ss -ltn | grep 47880`). The port is only published on loopback: nobody bypasses Caddy.
4. **Build and run**, from a clone of the repository:

   ```sh
   cd relay
   RELAY_GIT_SHA=$(git rev-parse --short HEAD) docker compose up -d --build
   ```

   `RELAY_GIT_SHA` is only reported by `GET /version` (see 6); without it, the relay says `unknown`.

5. **Caddy**: add to the Caddyfile, then reload Caddy.

   ```caddyfile
   jam.example.org {
       reverse_proxy 127.0.0.1:47880
   }
   ```

   Recommended, in the global options at the top of the Caddyfile: clients that send their headers slowly, or too many of them, are then refused before they reach the relay, which has no timeout for headers.

   ```caddyfile
   {
       servers {
           max_header_size 32KB
           timeouts {
               read_header 10s
           }
       }
   }
   ```

   This applies to every site of this Caddy, so merge it with an existing `servers` block. Do not add a `write` timeout: it would cut the state streams.

   Caddy handles the WebSocket and the state stream (`text/event-stream`, sent unbuffered) on its own, and sets `X-Forwarded-For`, which the relay reads (`RELAY_TRUST_PROXY=1` in the image).

6. **Check**: `curl http://127.0.0.1:47880/healthz` then `curl https://jam.example.org/healthz` answer `ok`; `curl https://jam.example.org/version` answers `seaglass-relay <version> <commit>` (#217), the version of `relay/Cargo.toml` and the commit built. Logs: `docker compose logs -f relay`.

Update: `git pull` then `RELAY_GIT_SHA=$(git rev-parse --short HEAD) docker compose up -d --build`, and check `/version`.

**Version**: `relay/Cargo.toml`'s version goes up with every change to `relay/` (or to the embedded page, `src-tauri/src/jam/page/`), so `/version` alone says whether a redeploy is due. Every file counts except Markdown, the lockfile and comments included; bump the crate's own entry in `Cargo.lock` with it (`cargo check` in `relay/` does it). CI checks it on every PR (`scripts/check-relay-version.sh`, #264; [`docs/release.md`](../docs/release.md), "Relay version check"): runnable locally with `bash scripts/check-relay-version.sh origin/main`. `/healthz` stays `ok`: the app compares it to exactly that when a relay is chosen (gitea#452).

## Development

```sh
cd relay
cargo test
SEAGLASS_RELAY_KEY=dev RELAY_PUBLIC_URL=http://127.0.0.1:8080 RELAY_BIND=127.0.0.1:8080 cargo run
```

Crate separate from the app (no workspace), tested by CI. A change to the relay alone does not change the app version (`scripts/check-version.sh` excludes it).
