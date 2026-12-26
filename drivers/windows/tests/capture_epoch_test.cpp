// SPDX-License-Identifier: MS-PL
#include "capture_buffer.h"
#include <algorithm>
#include <assert.h>
#include <stdio.h>
#include <vector>

// Reuse the same private/mapped memory across resets, as a real live stream
// does. The baseline build omits generation observation, matching 0.3.2.0.
struct CaptureEpoch {
    OddlyMicCaptureLayout layout;
    std::vector<int16_t> history, mapped;
    uint64_t position = 0, generation = 1;
    int16_t value = 1111;
#ifdef ODDLYMIC_TEST_UNFENCED_HISTORY
    uint64_t unread = 0;
#else
    OddlyMicCaptureCursor cursor = {};
#endif
    explicit CaptureEpoch(uint32_t notifications)
        : layout(OddlyMicMakeCaptureLayout(960 * notifications, notifications, 2, 96000)),
          history(layout.historyBytes / 2), mapped(layout.bufferBytes / 2) {}
    void resetSource(int16_t next) { ++generation; value = next; }
    void observe() {
#ifndef ODDLYMIC_TEST_UNFENCED_HISTORY
        cursor.Observe(generation, position, layout.packetBytes);
#endif
    }
    void advance(uint64_t bytes, bool resetDuringRead = false) {
        observe();
        OddlyMicWriteCapture(reinterpret_cast<unsigned char*>(history.data()),
            layout.historyBytes, position, bytes,
            [this, &resetDuringRead](unsigned char* destination, uint32_t count) {
                auto pcm = reinterpret_cast<int16_t*>(destination);
                for (uint32_t i = 0; i < count / 2; ++i) {
                    pcm[i] = value;
                    if (resetDuringRead && i == count / 4) {
                        resetSource(2222);
                        resetDuringRead = false;
                    }
                }
            }, [](uint64_t) {});
        position += bytes;
        observe();
    }
    OddlyMicReadablePacket publish(bool resetDuringPublish = false) {
#ifdef ODDLYMIC_TEST_UNFENCED_HISTORY
        auto packet = OddlyMicPublishCapturePacket(reinterpret_cast<unsigned char*>(mapped.data()),
            reinterpret_cast<unsigned char*>(history.data()), layout, position, unread);
        if (resetDuringPublish) resetSource(2222);
        if (packet.ready) unread = packet.next;
        return packet;
#else
        unsigned calls = 0;
        return OddlyMicPublishCurrentCapturePacket(reinterpret_cast<unsigned char*>(mapped.data()),
            reinterpret_cast<unsigned char*>(history.data()), layout, position, cursor,
            [this, &calls, resetDuringPublish]() {
                if (++calls == 2 && resetDuringPublish) resetSource(2222);
                return generation;
            });
#endif
    }
    std::vector<int16_t> packet(uint64_t number) const {
        const size_t start = static_cast<size_t>(number * layout.packetBytes % layout.bufferBytes) / 2;
        return {mapped.begin() + start, mapped.begin() + start + layout.packetBytes / 2};
    }
    void stopAndReuse() {
        resetSource(3333);
        position = 0;
#ifdef ODDLYMIC_TEST_UNFENCED_HISTORY
        unread = 0;
#else
        cursor = {};
#endif
    }
};

static void resets_invalidate_complete_but_unpublished_history() {
    unsigned stale = 0;
    for (uint32_t notifications : {1u, 2u}) {
        // RESET/reconnect, STOP writer, CLEANUP and capture RUN transitions all
        // advance the same production source generation, possibly several times
        // between capture observations.
        for (uint32_t changes : {1u, 2u, 5u}) {
            CaptureEpoch capture(notifications);
            capture.advance(1920);
            for (uint32_t i = 0; i < changes; ++i) capture.resetSource(2222);
            const auto old = capture.publish();
            if (old.ready) {
                fprintf(stderr, "FAIL: old packet %llu published after %u source resets (%u notifications)\n",
                    static_cast<unsigned long long>(old.number), changes, notifications);
                ++stale;
                continue;
            }
            capture.advance(960);
            const auto fresh = capture.publish();
            assert(fresh.ready && fresh.number == 2);
            const auto pcm = capture.packet(fresh.number);
            assert(std::all_of(pcm.begin(), pcm.end(), [](int16_t s) { return s == 2222; }));
        }
    }
    fflush(stderr);
    assert(stale == 0);
}

static void pause_resume_discards_the_partial_packet() {
    for (uint32_t notifications : {1u, 2u}) {
        for (uint32_t prefix : {2u, 96u, 480u, 958u}) {
            CaptureEpoch capture(notifications);
            capture.advance(1920 + prefix);
            const auto returned = capture.publish();
            assert(returned.ready);
            const auto returnedBytes = capture.packet(returned.number);
            capture.resetSource(0);     // RUN -> PAUSE; no position advance while paused.
            capture.observe();
            capture.resetSource(2222);  // PAUSE -> RUN, with preserved sample/packet sequence.
            capture.advance(960 - prefix);
            assert(capture.packet(returned.number) == returnedBytes);
            assert(!capture.publish().ready); // Never publish the mixed packet 2.
            capture.advance(960);
            const auto fresh = capture.publish();
            assert(fresh.ready && fresh.number == 3);
            const auto pcm = capture.packet(fresh.number);
            assert(std::all_of(pcm.begin(), pcm.end(), [](int16_t s) { return s == 2222; }));
        }
    }
}

static void resets_during_source_reads_or_publication_reject_mixed_data() {
    for (uint32_t notifications : {1u, 2u}) {
        CaptureEpoch duringRead(notifications);
        duringRead.advance(1920, true);
        assert(!duringRead.publish().ready);
        duringRead.advance(960);
        const auto clean = duringRead.publish();
        assert(clean.ready && clean.number == 2);
        const auto pcm = duringRead.packet(clean.number);
        assert(std::all_of(pcm.begin(), pcm.end(), [](int16_t s) { return s == 2222; }));

        CaptureEpoch duringPublish(notifications);
        duringPublish.advance(1920);
        assert(!duringPublish.publish(true).ready);
        assert(!duringPublish.publish().ready);
        duringPublish.advance(960);
        const auto fresh = duringPublish.publish();
        assert(fresh.ready && fresh.number == 2);
        const auto freshPcm = duringPublish.packet(fresh.number);
        assert(std::all_of(freshPcm.begin(), freshPcm.end(), [](int16_t s) { return s == 2222; }));
    }
}

static void repeated_resets_and_stop_reuse_keep_sequence_and_current_audio() {
    for (uint32_t notifications : {1u, 2u}) {
        CaptureEpoch capture(notifications);
        capture.advance(0); // Observe the initial source generation at position 0.
        uint64_t nextFreshByte = 0, previousPacket = 0;
        bool returned = false;
        uint64_t random = 0x65706f63;
        for (uint32_t step = 0; step < 25000; ++step) {
            random = random * 6364136223846793005ull + 1;
            if (random % 7 == 0) {
                capture.resetSource(static_cast<int16_t>(1000 + step % 20000));
                // Oracle: the first byte of an accepted packet must have been
                // captured after the most recent reset, even at partial offsets.
                nextFreshByte = capture.position;
            }
            capture.advance(((random >> 32) % 1800) * 2);
            const auto packet = capture.publish();
            if (!packet.ready) continue;
            assert(packet.number * 960 >= nextFreshByte);
            assert(!returned || packet.number > previousPacket);
            previousPacket = packet.number;
            returned = true;
            const auto pcm = capture.packet(packet.number);
            assert(std::all_of(pcm.begin(), pcm.end(), [&capture](int16_t s) { return s == capture.value; }));
        }
        capture.stopAndReuse();
        assert(!capture.publish().ready);
        capture.advance(480);
        assert(!capture.publish().ready);
        capture.advance(480);
        const auto first = capture.publish();
        assert(first.ready && first.number == 0);
        const auto pcm = capture.packet(first.number);
        assert(std::all_of(pcm.begin(), pcm.end(), [](int16_t s) { return s == 3333; }));
    }
}

int main() {
    resets_invalidate_complete_but_unpublished_history();
    pause_resume_discards_the_partial_packet();
    resets_during_source_reads_or_publication_reject_mixed_data();
    repeated_resets_and_stop_reuse_keep_sequence_and_current_audio();
    puts("PASS: 4 capture-epoch regressions; 50000 reset/capture interleavings; queued history, partial packets, in-flight resets, pause/resume and STOP memory reuse");
}
