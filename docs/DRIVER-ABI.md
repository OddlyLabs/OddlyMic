# OddlyMic Windows PCM ABI v1

Source of truth: drivers/windows/Shared/oddlymic.h. Implementations:
drivers/windows/Source/Main/pcm_control.cpp and crates/oddlymic-desktop/src/driver.rs.

This is a local Windows device contract, separate from the encrypted Android
network protocol. The prototype supports one root-enumerated adapter, one KS
capture pin instance, and one PCM writer. Windows shared-mode capture clients
can share the audio engine; simultaneous application behavior still needs testing.

## Device and access

- Hardware ID: ROOT\OddlyMic; kernel service: OddlyMic.
- Capture endpoint friendly name: OddlyMic Microphone.
- Private Win32 path: \\.\OddlyMicPcm.
- Query handles request GENERIC_READ. A writer requests GENERIC_READ | GENERIC_WRITE.
- Open with OPEN_EXISTING and FILE_SHARE_READ | FILE_SHARE_WRITE. The driver
  independently enforces one writer; a second writer receives STATUS_SHARING_VIOLATION.
- The control device ACL permits SYSTEM and administrators full access and local
  interactive users read/write. It is distinct from the audio endpoint ACL.
- Nested paths, unsupported operations, unowned writes, invalid sizes and versions
  are rejected. This is a local authorization boundary, not network pairing.

## Data

WriteFile supplies signed little-endian PCM16, mono, 48000 Hz. A write is nonempty,
sample aligned, and at most 1920 bytes (960 samples). The Rust 0.5.1 adapter writes
up to 960 bytes (480 samples / 10 ms) at a time, including partial blocks to
refill the observed deficit. Writes complete synchronously without
waiting for a reader. The ring stores 4800 samples / 100 ms maximum; the Rust
adapter targets 960 samples / 20 ms ahead of active capture. Each refill is
bounded by the initially queried deficit, so it cannot loop indefinitely while
capture continues. Delays between querying and writing can still reduce the
remaining queue. This target is not an end-to-end latency measurement.

Writing requires START and an online adapter. When no capture stream is RUNning,
writes succeed but their samples are discarded and counted. On overflow the
ring drops the oldest samples; on underrun the capture path fills silence and
continues advancing its audio clock. The audio callback uses preallocated data
and spin-locked, bounded copies. Delayed callbacks skip elapsed audio once rather
than iterating through arbitrarily many buffer revolutions.

The driver accepts only PCM. Parsing, cryptography, sample-clock compensation and
DSP belong to the Rust process.

Driver 0.3.2.0 candidate separates event-driven capture history from the mapped
WaveRT buffer. The timer and position queries write a private history of the
mapped buffer size plus one packet; GetReadPacket publishes one complete packet
under the position lock. The returned mapped packet remains unchanged until the
next GetReadPacket call acknowledges it. This adds bounded retention for delayed
reads, without waiting for the history to fill before returning a ready packet.
An overdue reader can still lose audio older than that history. Polled capture
continues to use the direct mapped ring. This does not change the PCM ABI or
establish an end-to-end latency guarantee; Windows runtime acceptance is pending.

Driver 0.3.3.0 candidate also observes the PCM source Generation before/after
capture progress and complete-packet publication. A generation change discards
unpublished history and the partial packet crossing that boundary. A reset
during source reads or packet copying invalidates that pending publication.
STOP resets the capture cursor with the stream position; PAUSE/RUN preserve the
packet sequence but skip a packet spanning the reset boundary. Already delivered
packets remain stable, and audio already buffered by Windows cannot be recalled.
The final generation observation is the publication boundary for a concurrent
reset. These notification-mode changes preserve ABI v1; actual Windows lifecycle
and scheduling behavior still require designated VMware acceptance.
Discarding unpublished capture history is separate from the PCM ring and is not
included in ABI v1 DroppedSamples. Zero ring counters do not prove gap-free capture.

## Controls

All controls use METHOD_BUFFERED and FILE_DEVICE_UNKNOWN.

| Operation | Code | Required access | Input | Output |
| --- | --- | --- | --- | --- |
| QUERY | 0x00226000 | FILE_READ_ACCESS | empty | 72-byte status |
| START | 0x0022a004 | FILE_WRITE_ACCESS, writer owner | 8-byte request | empty |
| STOP | 0x0022a008 | FILE_WRITE_ACCESS, writer owner | 8-byte request | empty |
| RESET | 0x0022a00c | FILE_WRITE_ACCESS, writer owner | 8-byte request | empty |

An 8-byte request contains two u32 little-endian fields: Size=8, Version=1.
START clears the ring and enables writing; STOP clears it and disables writing;
RESET clears it without changing the writer state. Counters remain cumulative.

The status uses natural 8-byte packing; u32 fields occupy offsets 0–31:
Size=72, Version=1, SampleRate=48000, Channels=1, BitsPerSample=16,
CapacitySamples=4800, QueuedSamples, Flags. Five u64 fields follow at offsets
32, 40, 48, 56, 64: Generation, WrittenSamples, ReadSamples,
UnderrunSamples, DroppedSamples.

Flags: bit 0 online; bit 1 START received; bit 2 capture RUN. Generation changes
on queue resets, writer lifecycle, capture RUN transitions, device stop/removal
and power transitions. Rust also tracks a network-buffer generation and issues
RESET on disconnect/reconnect, preventing an old session queue from persisting.

WrittenSamples counts PCM accepted into the ring; writes discarded while capture
is idle count only toward DroppedSamples. ReadSamples counts actual PCM copied
to capture, and UnderrunSamples counts missing PCM while online/started/capturing.
The counters are driver lifetime totals, not per-application recording totals.

## Lifecycle

Writer CLEANUP releases ownership, disables writing and clears history. CLOSE
is idempotent. A monitor handle cannot stop another writer. Capture pause/stop
clears the queue. Power down stops the writer; the desktop reconnect path starts
a fresh session when the device is available. The private object is deleted on
driver unload. Unsupported requests on that object never enter PortCls; requests
on audio device objects retain their original PortCls dispatch handlers.

The native backend currently polls status with a 1 ms timer-resolution request
while it is alive (3 ms active polling, 20 ms idle polling). An event-driven
producer notification path and power measurement remain future improvements.

Rust 0.5.1 records the largest active feeder observation interval and the number
of intervals over 10 ms, excluding idle time and capture generation changes.
Observed driver underrun/drop deltas are local to this output instance; raw ABI
counters remain cumulative. UI reads use a nonblocking publish path and cannot
hold the feeder's statistics lock. These counters identify scheduling gaps but
do not independently measure DPC latency or prove an upstream cause.
