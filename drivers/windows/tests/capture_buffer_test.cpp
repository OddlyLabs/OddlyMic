// SPDX-License-Identifier: MS-PL
#include "capture_buffer.h"
#include <algorithm>
#include <assert.h>
#include <stdio.h>
#include <vector>

// No Windows API, driver loading, or real audio. Exercise the production
// capture helpers with deterministic PCM and an engine paused during its read.
static int16_t sample(uint64_t index) {
    return static_cast<int16_t>(1 + (index * 7919) % 30000);
}

struct Capture {
    OddlyMicCaptureLayout layout;
    std::vector<int16_t> mapped, history;
    uint64_t position = 0, source = 0, unread = 0;
    uint64_t skipped = 0, readCalls = 0;
    explicit Capture(uint32_t notifications, uint32_t packetBytes = 960)
        : layout(OddlyMicMakeCaptureLayout(notifications * packetBytes, notifications, 2, 96000)),
          mapped(layout.bufferBytes / 2), history(layout.historyBytes / 2) {
        assert(layout.bufferBytes);
    }
    void advance(uint64_t bytes) {
        assert(bytes % 2 == 0);
#ifdef ODDLYMIC_TEST_DIRECT_DMA
        // Archived 0.3.1.0 semantics: WriteBytes writes the same mapped ring
        // that the engine reads after GetReadPacket releases its position lock.
        auto destination = reinterpret_cast<unsigned char*>(mapped.data());
        const uint32_t size = layout.bufferBytes;
#else
        auto destination = reinterpret_cast<unsigned char*>(history.data());
        const uint32_t size = layout.historyBytes;
#endif
        OddlyMicWriteCapture(destination, size, position, bytes,
            [this](unsigned char* output, uint32_t count) {
                assert(count % 2 == 0);
                auto pcm = reinterpret_cast<int16_t*>(output);
                for (uint32_t i = 0; i < count / 2; ++i) pcm[i] = sample(source++);
                ++readCalls;
            },
            [this](uint64_t count) { source += count / 2; skipped += count; });
        position += bytes;
    }
    OddlyMicReadablePacket publish() {
#ifdef ODDLYMIC_TEST_DIRECT_DMA
        auto packet = OddlyMicSelectPacket(position, layout.bufferBytes,
            layout.bufferBytes / layout.packetBytes, unread);
#else
        auto packet = OddlyMicPublishCapturePacket(
            reinterpret_cast<unsigned char*>(mapped.data()),
            reinterpret_cast<unsigned char*>(history.data()), layout, position, unread);
#endif
        if (packet.ready) unread = packet.next;
        return packet;
    }
    std::vector<int16_t> packet(uint64_t number) const {
        const size_t offset = static_cast<size_t>((number * layout.packetBytes) % layout.bufferBytes) / 2;
        return { mapped.begin() + offset, mapped.begin() + offset + layout.packetBytes / 2 };
    }
    void assertPacket(uint64_t number) const {
        const auto values = packet(number);
        for (size_t i = 0; i < values.size(); ++i) {
            assert(values[i] == sample(number * (layout.packetBytes / 2) + i));
        }
    }
};

static void returned_packet_survives_future_capture() {
    unsigned failures = 0;
    for (uint32_t notifications : { 1u, 2u }) {
        Capture capture(notifications);
        capture.advance(capture.layout.bufferBytes);
        const auto published = capture.publish();
        assert(published.ready);
        capture.assertPacket(published.number);
        const auto before = capture.packet(published.number);
        // The engine has only read a prefix when a timer/GetPosition advances.
        // The next millisecond wraps onto packet 0 with the old direct writer.
        capture.advance(96);
        const auto after = capture.packet(published.number);
        if (before != after) {
            fprintf(stderr, "FAIL: returned packet %llu changed while the engine was reading (%u notifications)\n",
                static_cast<unsigned long long>(published.number), notifications);
            fflush(stderr);
            ++failures;
            continue;
        }
        capture.advance(96000 * 60);
        assert(capture.packet(published.number) == before);
        const auto recovered = capture.publish();
        assert(recovered.ready && recovered.number > published.number);
        capture.assertPacket(recovered.number);
    }
    assert(failures == 0);
}

static void complete_packets_work_off_notification_boundaries() {
    for (uint32_t notifications : { 1u, 2u }) {
        for (uint32_t packetBytes : { 2u, 94u, 96u, 958u, 960u, 1440u }) {
            Capture capture(notifications, packetBytes);
            capture.advance(static_cast<uint64_t>(packetBytes) * 3 + 2);
            uint64_t expected = (capture.position > capture.layout.historyBytes)
                ? (capture.position - capture.layout.historyBytes + packetBytes - 1) / packetBytes : 0;
            for (;;) {
                const auto packet = capture.publish();
                if (!packet.ready) break;
                assert(packet.number == expected++);
                capture.assertPacket(packet.number);
                assert(packet.more == ((packet.number + 2) * packetBytes <= capture.position));
            }
            assert(expected == capture.position / packetBytes);
            assert(!capture.publish().ready);
        }
    }
}

static void interleaved_engine_reads_remain_whole_and_bounded() {
    for (uint32_t notifications : { 1u, 2u }) {
        Capture capture(notifications);
        uint64_t random = 0x4f4d;
        uint64_t last = 0;
        bool any = false;
        for (uint32_t step = 0; step < 100000; ++step) {
            random = random * 6364136223846793005ull + 1;
            const auto advance = ((random >> 32) % 8000) * 2;
            const auto oldCalls = capture.readCalls;
            capture.advance(advance);
            assert(capture.readCalls - oldCalls <= 2);
            const auto packet = capture.publish();
            if (!packet.ready) continue;
            assert(!any || packet.number > last);
            any = true;
            last = packet.number;
            capture.assertPacket(packet.number);
            const auto before = capture.packet(packet.number);
            capture.advance(((random >> 16) % 1024) * 2);
            assert(capture.packet(packet.number) == before);
        }
        // STOP/reopen resets sequence and contains no previously published data.
        Capture reopened(notifications);
        assert(!reopened.publish().ready);
        reopened.advance(960);
        const auto first = reopened.publish();
        assert(first.ready && first.number == 0);
        reopened.assertPacket(first.number);
        // Public packet number can wrap, but copy offsets keep full 64-bit time.
        Capture wrapped(notifications);
        wrapped.position = 0x100000000ull * 960;
        wrapped.source = wrapped.position / 2;
        wrapped.unread = 0x100000000ull;
        wrapped.advance(960 * 3 + 96);
        const auto packet = wrapped.publish();
        assert(packet.ready && packet.number >= 0x100000000ull);
        wrapped.assertPacket(packet.number);
    }
}

static void allocation_layout_keeps_whole_pcm_packets() {
    for (uint32_t notifications : { 1u, 2u }) {
        for (uint32_t requested = 0; requested < 4001; ++requested) {
            const auto layout = OddlyMicMakeCaptureLayout(requested, notifications, 2, 96000);
            const auto expected = requested / (notifications * 2) * notifications * 2;
            assert(layout.bufferBytes == expected);
            if (!expected) continue;
            assert(layout.packetBytes % 2 == 0);
            assert(layout.historyBytes == expected + expected / notifications);
            assert(layout.intervalMs >= 1);
        }
    }
    assert(!OddlyMicMakeCaptureLayout(1920, 0, 2, 96000).bufferBytes);
    assert(!OddlyMicMakeCaptureLayout(1920, 3, 2, 96000).bufferBytes);
    assert(!OddlyMicMakeCaptureLayout(1920, 2, 0, 96000).bufferBytes);
    assert(!OddlyMicMakeCaptureLayout(1920, 2, 2, 0).bufferBytes);
    assert(!OddlyMicMakeCaptureLayout(0xffffffffu, 1, 2, 96000).bufferBytes);
    assert(!OddlyMicMakeCaptureLayout(0xffffffffu, 2, 2, 96000).bufferBytes);
}

int main() {
    allocation_layout_keeps_whole_pcm_packets();
    returned_packet_survives_future_capture();
    complete_packets_work_off_notification_boundaries();
    interleaved_engine_reads_remain_whole_and_bounded();
    puts("PASS: 4 capture-buffer regressions; 200000 deterministic interleavings; whole packets, single/two notifications, wrap, reset and bounded long-stall work");
}
