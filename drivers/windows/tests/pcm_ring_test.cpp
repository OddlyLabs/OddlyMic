// SPDX-License-Identifier: MS-PL
#include "pcm_ring.h"
#include "sample_clock.h"
#include <assert.h>
#include <deque>
#include <random>
#include <stdio.h>

int main() {
    uint64_t ticks = 0, bytes = 0;
    OddlyMicClockAdvance advance = {};
    for (unsigned i = 0; i < 100000; ++i) {
        uint64_t elapsed = (i * 7919u) % 20001;
        ticks += elapsed;
        advance = OddlyMicAdvance(elapsed, advance.hnsCarry, advance.byteCarry, 96000);
        bytes += advance.bytes;
        assert(bytes == (ticks / 10000) * 96);
    }
    advance = OddlyMicAdvance(2ull * 24 * 60 * 60 * 10000000, 0, 0, 96000);
    assert(advance.bytes == 2ull * 24 * 60 * 60 * 96000);
    // 10 ms capture packets in a two-packet DMA buffer. A late callback must
    // report the latest completed packet, not advance the sequence by one.
    assert(OddlyMicCompletedPackets(959, 1920, 2) == 0);
    assert(OddlyMicCompletedPackets(960, 1920, 2) == 1);
    assert(OddlyMicCompletedPackets(1920, 1920, 2) == 2);
    assert(OddlyMicCompletedPackets(7200, 1920, 2) == 7);
    assert(OddlyMicCompletedPackets(2ull * 24 * 60 * 60 * 96000, 1920, 2) == 17280000);
    assert(OddlyMicCompletedPackets(960, 0, 2) == 0);
    assert(OddlyMicCompletedPackets(960, 1920, 0) == 0);
    assert(OddlyMicPacketStartBytes(1, 1920, 2) == 0);
    assert(OddlyMicPacketStartBytes(7, 1920, 2) == 5760);
    assert(OddlyMicPacketStartBytes(0, 1920, 2) == 0);
    assert(OddlyMicPacketStartBytes(1, 0, 2) == 0);
    assert(OddlyMicPacketStartBytes(1, 1920, 0) == 0);
    // Packet sequence wraps after ~497 days at 100 packets/s, but timestamp
    // correlation must continue to use the full capture clock.
    assert(OddlyMicPacketStartBytes(0x100000001ull, 1920, 2) == 0x100000000ull * 960);
    // Two completed packets are retained exactly at the buffer boundary.
    // Deliver both in order instead of skipping the first one when the audio
    // engine arrives after a delayed notification.
    auto packet = OddlyMicSelectPacket(1920, 1920, 2, 0);
    assert(packet.ready && packet.number == 0 && packet.more && packet.next == 1);
    packet = OddlyMicSelectPacket(1920, 1920, 2, packet.next);
    assert(packet.ready && packet.number == 1 && !packet.more && packet.next == 2);
    assert(!OddlyMicSelectPacket(1920, 1920, 2, packet.next).ready);
    // One millisecond of the next packet invalidates the oldest packet even
    // if the notification callback has not yet updated its packet counter.
    packet = OddlyMicSelectPacket(2016, 1920, 2, 0);
    assert(packet.ready && packet.number == 1 && !packet.more);
    packet = OddlyMicSelectPacket(0x100000002ull * 960, 1920, 2, 0x100000000ull);
    assert(packet.ready && packet.number == 0x100000000ull && packet.more);
    assert(!OddlyMicSelectPacket(959, 1920, 2, 0).ready);
    assert(!OddlyMicSelectPacket(960, 0, 2, 0).ready);
    assert(!OddlyMicSelectPacket(960, 1920, 0, 0).ready);
    assert(!OddlyMicSelectPacket(960, 1921, 2, 0).ready);
    // Oracle: no incomplete, overwritten, duplicate or unnecessarily skipped
    // packet at any byte position, including non-packet-aligned observations.
    for (uint32_t notifications = 1; notifications <= 4; ++notifications) {
        const uint32_t bufferBytes = 960 * notifications;
        for (uint64_t position = 0; position < 15000; position += 31) {
            for (uint64_t unread = 0; unread < 20; ++unread) {
                const auto selected = OddlyMicSelectPacket(position, bufferBytes, notifications, unread);
                uint64_t expected = unread;
                while (expected * 960 + bufferBytes < position) ++expected;
                const bool ready = (expected + 1) * 960 <= position;
                assert(selected.ready == ready);
                if (ready) {
                    assert(selected.number == expected && selected.next == expected + 1);
                    assert(selected.more == ((expected + 2) * 960 <= position));
                }
            }
        }
    }
    uint64_t capturePosition = 0;
    for (uint64_t elapsedMs : {3ull, 7ull, 65ull, 425000ull, 5ull}) {
        capturePosition += elapsedMs * 96;
        const auto packets = OddlyMicCompletedPackets(capturePosition, 1920, 2);
        // The reported last complete packet remains intact in the last DMA
        // revolution even when a callback was delayed for several minutes.
        assert(packets * 960 <= capturePosition && capturePosition < (packets + 1) * 960);
        if (packets) {
            const auto packetStart = OddlyMicPacketStartBytes(packets, 1920, 2);
            assert(capturePosition - packetStart >= 960 && capturePosition - packetStart < 1920);
            // Same position/time correlation as GetReadPacket, with a 100 s
            // arbitrary clock origin. Packet 0 starts at that origin.
            const uint64_t clockOrigin = 100ull * 10000000;
            const auto nowHns = clockOrigin + capturePosition * 10000000 / 96000;
            const auto packetTime = nowHns - (capturePosition - packetStart) * 10000000 / 96000;
            assert(packetTime == clockOrigin + (packets - 1) * 100000);
        }
    }
    OddlyMicRing ring = {};
    std::deque<int16_t> oracle;
    std::mt19937 random(0x4f4d);
    uint64_t read = 0, written = 0, missing = 0, dropped = 0;
    int16_t source[ODDLYMIC_MAX_WRITE_SAMPLES];
    int16_t output[2048];
    assert(!ring.Push(source, 0));
    assert(!ring.Push(source, ODDLYMIC_MAX_WRITE_SAMPLES + 1));
    assert(!ring.Push(nullptr, 1));
    for (unsigned step = 0; step < 100000; ++step) {
        if (random() % 101 == 0) { ring.Clear(); oracle.clear(); }
        else if (random() % 3) {
            unsigned count = 1 + random() % ODDLYMIC_MAX_WRITE_SAMPLES;
            for (unsigned i = 0; i < count; ++i) source[i] = static_cast<int16_t>(random());
            for (unsigned i = 0; i < count; ++i) oracle.push_back(source[i]);
            while (oracle.size() > ODDLYMIC_CAPACITY_SAMPLES) { oracle.pop_front(); ++dropped; }
            assert(ring.Push(source, count)); written += count;
        } else {
            unsigned count = 1 + random() % 2048;
            ring.Pull(output, count);
            for (unsigned i = 0; i < count; ++i) {
                if (oracle.empty()) { assert(output[i] == 0); ++missing; }
                else { assert(output[i] == oracle.front()); oracle.pop_front(); ++read; }
            }
        }
        assert(ring.count == oracle.size());
        assert(ring.written == written && ring.read == read);
        assert(ring.underrun == missing && ring.dropped == dropped);
    }
    ring.Clear(); ring.Pull(output, 2048);
    for (auto sample : output) assert(sample == 0);
    printf("PASS: 100000 randomized wrap/overflow/underrun/reset operations; ABI status=%zu request=%zu\n", sizeof(OddlyMicStatus), sizeof(OddlyMicRequest));
}
