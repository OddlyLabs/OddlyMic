// SPDX-License-Identifier: MS-PL
// OddlyMic PCM ABI v1. Windows x64, little endian, fixed-width fields.
#pragma once
#ifdef _KERNEL_MODE
using uint32_t = unsigned int;
using uint64_t = unsigned __int64;
using int16_t = short;
#else
#include <stdint.h>
#endif

#define ODDLYMIC_ABI_VERSION 1u
#define ODDLYMIC_SAMPLE_RATE 48000u
#define ODDLYMIC_CAPACITY_SAMPLES 4800u
#define ODDLYMIC_MAX_WRITE_SAMPLES 960u
#define ODDLYMIC_IOCTL_QUERY 0x00226000u
#define ODDLYMIC_IOCTL_START 0x0022a004u
#define ODDLYMIC_IOCTL_STOP  0x0022a008u
#define ODDLYMIC_IOCTL_RESET 0x0022a00cu
#define ODDLYMIC_FLAG_ONLINE 1u
#define ODDLYMIC_FLAG_STARTED 2u
#define ODDLYMIC_FLAG_CAPTURING 4u

#pragma pack(push, 8)
struct OddlyMicRequest { uint32_t Size; uint32_t Version; };
struct OddlyMicStatus {
    uint32_t Size, Version, SampleRate, Channels, BitsPerSample;
    uint32_t CapacitySamples, QueuedSamples, Flags;
    uint64_t Generation, WrittenSamples, ReadSamples, UnderrunSamples, DroppedSamples;
};
#pragma pack(pop)
static_assert(sizeof(OddlyMicRequest) == 8, "Request ABI layout");
static_assert(sizeof(OddlyMicStatus) == 72, "Status ABI layout");
