# OddlyMic protocol v1

TCP remains the default in OddlyMic 0.3.0 and is the only ADB USB mode. The optional authenticated UDP transport uses a distinct prologue and framing, documented in [protocol v2](PROTOCOL-V2.md). Both endpoints must explicitly select the same mode; there is no automatic downgrade. The following specification describes v1 only.

The Android sender initiates TCP to a user-configured IP literal and port (default 48763). USB uses the identical protocol through ADB reverse. Neither endpoint contacts a cloud service.

Pairing uses a cryptographically random 32-byte shared secret, represented as 64 hexadecimal characters. The key is never transmitted in plaintext. A short numeric PIN is not interchangeable with this key.

The implementation uses the snow library and the standard Noise pattern `Noise_NNpsk0_25519_ChaChaPoly_BLAKE2s`. The authenticated prologue is `OddlyMic/v1/48000/mono/s16le/480`. Fresh ephemeral keys are generated on every connection. The initiator writes the first empty-payload handshake message; the responder verifies it and writes the second. Successful transport authentication depends on possession of the shared pairing secret. This does not certify a device identity independently of that secret.

Every handshake or transport record is framed by a two-byte unsigned big-endian length. Length must be 1–1024. Fragmented reads are accepted within the operation deadline. Incomplete records at EOF/deadline, invalid lengths, authentication errors, unexpected sequences, and I/O errors terminate the connection; the parser never tries to resume a damaged record.

Each encrypted audio message contains an eight-byte unsigned big-endian sequence followed by exactly 480 signed 16-bit little-endian PCM samples. Sample rate is fixed at 48000 Hz, mono, i.e. 10 ms per frame. Sequences start at zero and increase exactly once per message in that session. Noise transport nonces additionally authenticate ordering and reject replays.

The socket connect timeout is two seconds. Starting with Android 0.5.6 / Windows 0.5.2 candidates, the complete Noise handshake has one two-second monotonic deadline, and each complete audio record has its own two-second deadline. Short reads/writes consume the remaining budget rather than restarting it. Each socket operation receives only the remaining time. TCP_NODELAY is enabled. A timeout or cancellation discards the connection and partial record; the next attempt uses fresh Noise state. These are application budgets, not hard real-time guarantees under arbitrary system scheduling.

Stopping a sender or receiver marks its lifetime cancelled and shuts down a registered clone of its active TCP socket, waking blocked reads/writes. Socket registration and cancellation share a lock so a concurrent stop cannot miss a newly registered connection. The clone is unregistered when that operation scope ends; stopping another sender instance does not affect it. There is no polling helper thread. A connect attempt that has not returned a socket is still bounded by the existing two-second connect timeout; cancellation cannot interrupt that OS connect call. The Android microphone is released before waiting for sender teardown.

The Windows 0.7.3 candidate uses nonblocking TCP operations while a deadline is active. On WouldBlock it waits for socket readiness with WSAPoll in intervals of at most 50 ms, rechecking cancellation and the original record deadline. It never retries a potentially partial timed-out write. This applies to the TCP handshake used by the UDP modes as well. The Windows runtime checks are pending in the designated VMware guest.

The sender retains at most three recent audio frames while connecting or waiting to send. It clears them after a successful handshake. No microphone history is replayed after reconnection. During normal connection, OS TCP buffers and retransmission may still contribute latency. Native-driver continuity and end-to-end latency require separate measurement.

Android 0.7.6 checks frame age before TCP encryption. A block held for at least 100 ms since local submission is discarded without consuming a record sequence or nonce. The check also applies to USB. It cannot recall a write already in progress. See [sender expiry](SENDER-FRAME-EXPIRY.md).

Starting with Android 0.7.4, the TCP sender compares each dequeued frame's mute revision with the current revision before encryption. A frame held across a mute transition is dropped and counted as one dropped 10 ms frame, including a mute/unmute cycle that returns to the original boolean value. Dropping before encryption preserves Noise and record sequence continuity. Repeating the same mute value does not invalidate frames. This is a pre-send observation, not an atomic boundary with socket writes; frames already entering encryption/transmission or queued downstream cannot be recalled. See [mute generation handling and verification scope](TCP-MUTE-GENERATION.md).

The receiver preloads three frames and retains at most ten. Its playback buffer estimates mean queue depth over 100 ms windows and applies slowly varying linear-interpolation clock correction, limited to ±2000 ppm with bounded integral and slew. On overflow it discards old audio back to the prefill target. On underrun it emits silence and re-primes. A stream disconnect clears its audio queue and increments an epoch; the native driver backend also flushes its PCM queue when this epoch changes. A single authenticated client occupies the receiver at a time. These receiver changes do not alter protocol v1 or require updating the Android APK.

There are no remote-control commands and no network path that invokes su. Root operations only originate in the local Android UI and installed module.

