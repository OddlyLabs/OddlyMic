// SPDX-License-Identifier: MS-PL
#pragma once
#include "oddlymic.h"
struct OddlyMicClockAdvance { uint64_t bytes, hnsCarry; uint32_t byteCarry; };
inline OddlyMicClockAdvance OddlyMicAdvance(uint64_t elapsedHns, uint64_t hnsCarry, uint32_t byteCarry, uint32_t bytesPerSecond) {
    const uint64_t elapsed = elapsedHns + hnsCarry;
    const uint64_t milliseconds = elapsed / 10000;
    const uint64_t fractionalBytes = (milliseconds % 1000) * bytesPerSecond + byteCarry;
    return { (milliseconds / 1000) * bytesPerSecond + fractionalBytes / 1000,
        elapsed % 10000, static_cast<uint32_t>(fractionalBytes % 1000) };
}
// A packet is complete only after all its bytes have advanced. Derive the
// sequence from position so delayed callbacks skip overwritten DMA packets.
inline uint64_t OddlyMicCompletedPackets(uint64_t linearBytes, uint32_t bufferBytes, uint32_t notifications) {
    if (!notifications || bufferBytes < notifications) return 0;
    return linearBytes / (bufferBytes / notifications);
}
// GetReadPacket timestamps the first sample of the last completed packet.
// Use the 64-bit completed count; the public 32-bit packet number may have wrapped.
inline uint64_t OddlyMicPacketStartBytes(uint64_t completedPackets, uint32_t bufferBytes, uint32_t notifications) {
    if (!completedPackets || !notifications || bufferBytes < notifications) return 0;
    return (completedPackets - 1) * (bufferBytes / notifications);
}

struct OddlyMicReadablePacket { bool ready, more; uint64_t number, next; };
// Position queries can advance DMA independently of the notification callback.
// Select the oldest unread packet still wholly retained in that actual buffer,
// skipping partial overwrites and preserving the internal 64-bit sequence.
inline OddlyMicReadablePacket OddlyMicSelectPacket(uint64_t linearBytes, uint32_t bufferBytes,
    uint32_t notifications, uint64_t nextUnread) {
    if (!notifications || bufferBytes < notifications || bufferBytes % notifications)
        return { false, false, 0, nextUnread };
    const uint64_t packetBytes = bufferBytes / notifications;
    const uint64_t completed = linearBytes / packetBytes;
    const uint64_t oldestByte = linearBytes > bufferBytes ? linearBytes - bufferBytes : 0;
    const uint64_t oldestPacket = oldestByte / packetBytes + (oldestByte % packetBytes != 0);
    const uint64_t number = nextUnread > oldestPacket ? nextUnread : oldestPacket;
    if (number >= completed) return { false, false, 0, nextUnread };
    return { true, number + 1 < completed, number, number + 1 };
}
