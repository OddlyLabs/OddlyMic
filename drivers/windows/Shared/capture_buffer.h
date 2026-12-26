// SPDX-License-Identifier: MS-PL
#pragma once
#include "sample_clock.h"
#include <string.h>

struct OddlyMicCaptureLayout {
    uint32_t bufferBytes, packetBytes, historyBytes, intervalMs;
};

// WaveRT supports one or two notifications per buffer. Round down in whole
// packets, with each packet containing whole PCM samples. The private history
// has one extra packet so an in-progress packet cannot overwrite the most
// recent completed packet, including single-notification mode.
inline OddlyMicCaptureLayout OddlyMicMakeCaptureLayout(uint32_t requestedBytes,
    uint32_t notifications, uint32_t blockAlign, uint32_t bytesPerSecond) {
    if ((notifications != 1 && notifications != 2) || !blockAlign || !bytesPerSecond)
        return {};
    const uint64_t quantum = static_cast<uint64_t>(notifications) * blockAlign;
    const uint64_t buffer = requestedBytes - requestedBytes % quantum;
    if (!buffer) return {};
    const uint64_t packet = buffer / notifications;
    const uint64_t history = buffer + packet;
    if (history > 0xffffffffull) return {};
    const uint64_t interval = packet * 1000 / bytesPerSecond;
    return { static_cast<uint32_t>(buffer), static_cast<uint32_t>(packet),
        static_cast<uint32_t>(history), static_cast<uint32_t>(interval ? interval : 1) };
}

// Caller holds the position lock. Work stays bounded by one history revolution
// even after a long stall; PCM before that retained interval is skipped once.
template<class Read, class Skip>
inline void OddlyMicWriteCapture(unsigned char* destination, uint32_t bufferBytes,
    uint64_t linearBytes, uint64_t advanceBytes, Read read, Skip skip) {
    if (!destination || !bufferBytes) return;
    uint32_t offset = static_cast<uint32_t>(linearBytes % bufferBytes);
    if (advanceBytes > bufferBytes) {
        const uint64_t skipped = advanceBytes - bufferBytes;
        skip(skipped);
        offset = static_cast<uint32_t>((offset + skipped) % bufferBytes);
        advanceBytes = bufferBytes;
    }
    while (advanceBytes) {
        const uint32_t available = bufferBytes - offset;
        const uint32_t count = advanceBytes < available
            ? static_cast<uint32_t>(advanceBytes) : available;
        read(destination + offset, count);
        offset = (offset + count) % bufferBytes;
        advanceBytes -= count;
    }
}

// GetReadPacket acknowledges the previous packet. Only this method writes the
// mapped buffer in event-driven capture mode; timers/position queries advance
// private history instead. A returned packet is therefore stable until the next
// GetReadPacket call, even across DMA wraps or a delayed engine consumer.
inline OddlyMicReadablePacket OddlyMicPublishCapturePacket(unsigned char* mapped,
    const unsigned char* history, const OddlyMicCaptureLayout& layout,
    uint64_t linearBytes, uint64_t nextUnread) {
    if (!mapped || !history || !layout.packetBytes || !layout.bufferBytes ||
        layout.bufferBytes % layout.packetBytes ||
        static_cast<uint64_t>(layout.bufferBytes) + layout.packetBytes != layout.historyBytes)
        return { false, false, 0, nextUnread };
    const uint32_t historyPackets = layout.historyBytes / layout.packetBytes;
    const auto selected = OddlyMicSelectPacket(linearBytes, layout.historyBytes,
        historyPackets, nextUnread);
    if (!selected.ready) return selected;
    const uint64_t start = selected.number * layout.packetBytes;
    memcpy(mapped + start % layout.bufferBytes, history + start % layout.historyBytes,
        layout.packetBytes);
    return selected;
}

// Source generation changes on writer/reset/capture lifecycle transitions.
// Keep already returned mapped data stable, but discard all older unpublished
// packets and any packet with a prefix from before the observed boundary.
struct OddlyMicCaptureCursor {
    uint64_t nextUnread, sourceGeneration;
    bool generationKnown;

    bool Observe(uint64_t generation, uint64_t linearBytes, uint32_t packetBytes) {
        if (generationKnown && sourceGeneration == generation) return false;
        generationKnown = true;
        sourceGeneration = generation;
        if (packetBytes) {
            const uint64_t freshPacket = linearBytes / packetBytes + (linearBytes % packetBytes != 0);
            if (nextUnread < freshPacket) nextUnread = freshPacket;
        }
        return true;
    }
};

template<class Generation>
inline OddlyMicReadablePacket OddlyMicPublishCurrentCapturePacket(unsigned char* mapped,
    const unsigned char* history, const OddlyMicCaptureLayout& layout,
    uint64_t linearBytes, OddlyMicCaptureCursor& cursor, Generation generation) {
    cursor.Observe(generation(), linearBytes, layout.packetBytes);
    const auto packet = OddlyMicPublishCapturePacket(mapped, history, layout,
        linearBytes, cursor.nextUnread);
    if (!packet.ready) return packet;
    // A concurrent source reset while copying invalidates this publication too.
    // The final observation is the publication boundary: resets after it are
    // handled on the next capture/read call, like data already handed to the OS.
    if (cursor.Observe(generation(), linearBytes, layout.packetBytes))
        return { false, false, 0, cursor.nextUnread };
    cursor.nextUnread = packet.next;
    return packet;
}
