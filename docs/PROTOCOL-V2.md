# OddlyMic v2: authenticated UDP PCM (experimental)

Version 0.3 adds an explicit UDP option on Android, desktop and CLI. TCP/USB v1 remains the default. Both ends must select the same mode; there is no silent fallback. No WO Mic protocol compatibility is intended. Opus is not implemented in this version.

## Session setup

The Android/synthetic sender connects to the receiver over TCP. The receiver binds UDP to the same address and port as TCP (default 48763); the sender binds an ephemeral UDP port. Both peers use the existing 256-bit pairing secret with `Noise_NNpsk0_25519_ChaChaPoly_BLAKE2s`, fresh ephemeral keys, and the authenticated prologue `OddlyMic/v2/udp-pcm/48000/mono/s16le/480`.

Each Noise handshake payload contains exactly two bytes: the peer's UDP port in network byte order. The UDP address is the TCP peer IP plus this authenticated port. Both sides then exchange the encrypted payload `ready`, using transport nonce 0 in their respective directions. Only after verifying it does a session become ready. Handshake records use a BE16 length, 1–128 bytes. Android 0.5.6 / Windows 0.5.2 candidates give the complete Noise exchange and both ready messages one shared two-second deadline, including fragmented reads/writes. Incomplete records at EOF/deadline, I/O errors or unexpected payloads terminate setup. Stop shuts down the active handshake socket to wake blocking I/O; socket connect still has its separate two-second timeout. See the cancellation boundaries in [protocol v1](PROTOCOL.md). No wire-format or nonce-domain changes are made.

This uses `snow::StatelessTransportState` to support datagram loss and reordering. Key agreement and AEAD remain in Snow. The application allocates nonces and enforces a replay window. Possession of the pairing secret identifies the paired group, not a separate certified device identity.

## Nonces and media packets

Keys are directional. For each direction, control nonces use the lower half of the u64 space (ready=0, heartbeat starts at 1); media nonces have bit 63 set and a per-session transmission counter in the lower bits. Counter exhaustion terminates the session before reusing a nonce. A nonce is consumed before a socket send, including failed sends. Reconnect creates fresh keys and resets only transport counters.

Each UDP packet is exactly 993 bytes:

| Bytes | Meaning |
| --- | --- |
| 0–7 | BE64 explicit media nonce |
| 8–992 | ChaChaPoly ciphertext and 16-byte authentication tag |

The 969-byte authenticated plaintext is `type=1` (one byte), BE64 capture sample count (eight bytes), followed by exactly 480 mono PCM16LE samples at 48 kHz. Capture sample count advances by 480 on every submitted capture frame, including frames discarded by the bounded sender queue or while reconnecting. It is aligned to 480 and is not a wall clock. It cannot measure one-way network latency without clock synchronization.

Packets from a different source IP/port, malformed sizes, invalid nonce domains, invalid AEAD tags and unaligned capture counters are rejected. A 128-packet replay window allows limited reordering. It is updated only after authentication and payload validation, so forged high sequence numbers cannot suppress subsequent genuine packets. Datagrams from prior sessions fail authentication. There is no retransmission of old audio.

## Control liveness

Every 500 ms each side sends a length-prefixed encrypted heartbeat: `type=2`, BE64 count of authenticated media packets received in that session. Control nonces are implicit and strictly consecutive. The nonblocking parser retains incomplete TCP records, bounds pending buffers to one 27-byte record, and caps work per poll.

No complete authenticated heartbeat for three seconds closes the session. The receiver also times out after three seconds without valid media. Once the sender starts sending, lack of advancing authenticated media feedback for three seconds triggers reconnection even if TCP is still alive. Socket closure is observed immediately when polled. Invalid UDP packets do not update liveness. User stop closes the session; the existing recording-intent and Root-stop rules still apply.

## Reordering and playback

Android 0.7.6 checks the 100 ms local submission age before PCM encryption and again before UDP send. Dropped frames leave a gap in capture positions. An encrypted packet that expires before send consumes its nonce. See [sender expiry](SENDER-FRAME-EXPIRY.md).

The receiver orders packets by capture sample count, holds at most a ten-frame window, and allows 20 ms for startup reordering or a missing frame when later frames are already available. An unrecovered gap produces the corresponding 10 ms of silence; a late arrival is discarded. Long discontinuities resync to current audio instead of synthesizing an unbounded backlog, and invalidate the existing output buffers.

From Windows 0.6.1, a resync fixes the earliest capture position it will accept, including during its new 20 ms prefill. Delayed packets before that cutover are counted as late and cannot reopen discarded audio or trigger another resync by moving the starting point backwards. Packets at or after the cutover can still be reordered; initial session startup keeps its original reorder behavior.

Starting with Windows 0.7.3, each pending packet also has a local 100 ms lifetime from first admission. On ingress and drain the receiver skips through the highest expired capture position, including earlier arrivals and gaps. It invalidates queued playback and starts a new 20 ms prefill at the first remaining or next accepted packet. Duplicates cannot extend the lifetime. This clock excludes time spent in the network and kernel. See [receive recovery](UDP-RECEIVE-EXPIRY.md).

Ordered audio enters the existing adaptive playback buffer (30 ms prefill, 100 ms capacity, bounded clock correction) and then the selected output backend. Startup reorder waiting adds to startup buffering. End-to-end latency still requires measurement.

Telemetry distinguishes authenticated input frames, reordered packets, late packets, concealed/skipped capture frames, rejected datagrams and resyncs. Authenticated input includes structurally valid frames later discarded by the timeline; it is not a count of played frames. Rejected combines replay/authentication/source/size failures; it is not a count of network loss. `lost` counts capture timeline slots skipped or concealed, which can include sender queue drops and positions abandoned at resync. A final missing tail without a later timestamp is not inferable from this counter.

## Use and validation

Select UDP mode on both apps, or add `--udp` to `receive` and `test-tone`. `receive --udp --native-driver` exposes audio through OddlyMic Microphone. The firewall helper accepts `-Udp` to add the required UDP rule alongside TCP. USB/ADB uses TCP mode.

The runtime lab runs in the designated VMware Windows guest. `driver-self-test --encrypted --udp` checks the real sender, receiver, ordering buffer, adaptive playback, PCM driver and WASAPI capture with synthetic audio. Unit/integration executables additionally exercise wrong secrets, ciphertext/nonce tampering, replay, cross-session rejection, reordering, missing packets, TCP fragmentation, control shutdown and sender reconnection. Actual run results are recorded separately in VERIFICATION.md.

Implementation references: `crates/oddlymic-core/src/datagram.rs`, `timeline.rs`, `sender.rs`, and `crates/oddlymic-desktop/src/receiver.rs`. Snow 0.9.7's local source documents stateless transport nonce responsibility. This experimental format will need explicit versioning for any codec or wire-format changes.
