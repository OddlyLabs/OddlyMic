// SPDX-License-Identifier: MS-PL
#pragma once
#include "oddlymic.h"
#include <string.h>

// No allocation, OS calls, or internal locks. The caller serializes all access.
// The same implementation is exercised by the native host tests and the driver.
struct OddlyMicRing {
    int16_t samples[ODDLYMIC_CAPACITY_SAMPLES];
    uint32_t head, count;
    uint64_t written, read, underrun, dropped;

    void Clear() {
        memset(samples, 0, sizeof(samples));
        head = count = 0;
    }
    bool Push(const int16_t* source, uint32_t length) {
        if (!source || !length || length > ODDLYMIC_MAX_WRITE_SAMPLES) return false;
        // Keep the most recent audio if the producer outruns capture.
        uint32_t discard = count + length > ODDLYMIC_CAPACITY_SAMPLES
            ? count + length - ODDLYMIC_CAPACITY_SAMPLES : 0;
        head = (head + discard) % ODDLYMIC_CAPACITY_SAMPLES;
        count -= discard;
        dropped += discard;
        uint32_t tail = (head + count) % ODDLYMIC_CAPACITY_SAMPLES;
        uint32_t first = length < ODDLYMIC_CAPACITY_SAMPLES - tail
            ? length : ODDLYMIC_CAPACITY_SAMPLES - tail;
        memcpy(samples + tail, source, first * sizeof(int16_t));
        memcpy(samples, source + first, (length - first) * sizeof(int16_t));
        count += length;
        written += length;
        return true;
    }
    void Pull(int16_t* destination, uint32_t length) {
        uint32_t available = length < count ? length : count;
        uint32_t first = available < ODDLYMIC_CAPACITY_SAMPLES - head
            ? available : ODDLYMIC_CAPACITY_SAMPLES - head;
        memcpy(destination, samples + head, first * sizeof(int16_t));
        memcpy(destination + first, samples, (available - first) * sizeof(int16_t));
        memset(destination + available, 0, (length - available) * sizeof(int16_t));
        head = (head + available) % ODDLYMIC_CAPACITY_SAMPLES;
        count -= available;
        read += available;
        underrun += length - available;
    }
};
