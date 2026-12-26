// SPDX-License-Identifier: MS-PL
// Explicit runtime test for the installed OddlyMic control device.
// No physical audio devices are opened and no boot settings are changed.
#include <windows.h>
#include <stdio.h>
#include <stdexcept>
#include "oddlymic.h"

struct Handle {
    HANDLE value = INVALID_HANDLE_VALUE;
    explicit Handle(DWORD access) {
        value = CreateFileW(L"\\\\.\\OddlyMicPcm", access, FILE_SHARE_READ | FILE_SHARE_WRITE,
            nullptr, OPEN_EXISTING, 0, nullptr);
    }
    ~Handle() { if (value != INVALID_HANDLE_VALUE) CloseHandle(value); }
    Handle(const Handle&) = delete;
    Handle& operator=(const Handle&) = delete;
};
static void Require(bool condition, const char* message) {
    if (!condition) {
        fprintf(stderr, "FAIL: %s (Win32 %lu)\n", message, GetLastError());
        throw std::runtime_error(message);
    }
}
static BOOL Control(HANDLE handle, DWORD code, const void* input, DWORD inputSize,
    void* output = nullptr, DWORD outputSize = 0) {
    DWORD returned = 0;
    return DeviceIoControl(handle, code, const_cast<void*>(input), inputSize,
        output, outputSize, &returned, nullptr);
}
static OddlyMicStatus Status(HANDLE handle) {
    OddlyMicStatus status = {};
    DWORD returned = 0;
    Require(DeviceIoControl(handle, ODDLYMIC_IOCTL_QUERY, nullptr, 0, &status,
        sizeof(status), &returned, nullptr) != FALSE, "status query");
    Require(returned == sizeof(status) && status.Size == sizeof(status) &&
        status.Version == ODDLYMIC_ABI_VERSION, "status size/version");
    Require(status.SampleRate == 48000 && status.Channels == 1 && status.BitsPerSample == 16, "PCM format");
    Require(status.QueuedSamples <= status.CapacitySamples, "bounded queue");
    return status;
}
int wmain(int argc, wchar_t** argv) {
    if (argc != 2 || wcscmp(argv[1], L"--run") != 0) {
        puts("Usage: OddlyMicDriverContractTest.exe --run\nRun in the isolated driver test system with capture apps closed.");
        return argc == 2 && wcscmp(argv[1], L"--help") == 0 ? 0 : 2;
    }
    try {
        Handle monitor(GENERIC_READ);
        Require(monitor.value != INVALID_HANDLE_VALUE, "open read-only monitor");
        const auto initial = Status(monitor.value);
        Require((initial.Flags & ODDLYMIC_FLAG_ONLINE) != 0, "device online");
        Require((initial.Flags & ODDLYMIC_FLAG_CAPTURING) == 0, "close recording applications before the test");
        const OddlyMicRequest request = {sizeof(request), ODDLYMIC_ABI_VERSION};
        Require(!Control(monitor.value, ODDLYMIC_IOCTL_START, &request, sizeof(request)), "read-only handle must not START");
        OddlyMicStatus shortOutput = {};
        Require(!Control(monitor.value, ODDLYMIC_IOCTL_QUERY, nullptr, 0, &shortOutput, sizeof(shortOutput) - 1), "short status output must fail");
        Require(!Control(monitor.value, ODDLYMIC_IOCTL_QUERY, &request, sizeof(request), &shortOutput, sizeof(shortOutput)), "QUERY input must fail");
        {
            Handle writer(GENERIC_READ | GENERIC_WRITE);
            Require(writer.value != INVALID_HANDLE_VALUE, "open writer");
            {
                Handle second(GENERIC_READ | GENERIC_WRITE);
                Require(second.value == INVALID_HANDLE_VALUE && GetLastError() == ERROR_SHARING_VIOLATION, "second writer rejected");
            }
            Status(monitor.value);
            Require(!Control(writer.value, ODDLYMIC_IOCTL_START, nullptr, 0), "truncated START must fail");
            OddlyMicRequest badVersion = {sizeof(request), ODDLYMIC_ABI_VERSION + 1};
            Require(!Control(writer.value, ODDLYMIC_IOCTL_START, &badVersion, sizeof(badVersion)), "wrong ABI version must fail");
            OddlyMicRequest badSize = {sizeof(request) + 1, ODDLYMIC_ABI_VERSION};
            Require(!Control(writer.value, ODDLYMIC_IOCTL_START, &badSize, sizeof(badSize)), "wrong ABI size must fail");
            DWORD spareOutput = 0;
            Require(!Control(writer.value, ODDLYMIC_IOCTL_START, &request, sizeof(request), &spareOutput, sizeof(spareOutput)), "unexpected START output must fail");
            Require(!Control(writer.value, 0x0022a010u, &request, sizeof(request)), "unknown control code must fail");
            Require((Status(writer.value).Flags & ODDLYMIC_FLAG_STARTED) == 0, "rejected requests must not start writer");
            Require(Control(writer.value, ODDLYMIC_IOCTL_START, &request, sizeof(request)) != FALSE, "valid START");
            BYTE pcm[ODDLYMIC_MAX_WRITE_SAMPLES * 2 + 2] = {};
            DWORD written = 0;
            Require(!WriteFile(writer.value, pcm, 1, &written, nullptr), "odd byte count rejected");
            Require(!WriteFile(writer.value, pcm, sizeof(pcm), &written, nullptr), "oversize write rejected");
            const auto beforeIdle = Status(writer.value);
            Require(WriteFile(writer.value, pcm, 960, &written, nullptr) != FALSE && written == 960, "valid idle write");
            const auto afterIdle = Status(writer.value);
            Require(afterIdle.QueuedSamples == 0 && afterIdle.DroppedSamples == beforeIdle.DroppedSamples + 480, "idle audio discarded");
            Require(Control(writer.value, ODDLYMIC_IOCTL_RESET, &request, sizeof(request)) != FALSE, "RESET");
            Require(Status(writer.value).Generation > afterIdle.Generation, "RESET changes generation");
            Require(Control(writer.value, ODDLYMIC_IOCTL_STOP, &request, sizeof(request)) != FALSE, "STOP");
            Require(!WriteFile(writer.value, pcm, 960, &written, nullptr), "write after STOP rejected");
            Require(Control(writer.value, ODDLYMIC_IOCTL_START, &request, sizeof(request)) != FALSE, "restart before unclean close");
        }
        const auto afterClose = Status(monitor.value);
        Require((afterClose.Flags & ODDLYMIC_FLAG_STARTED) == 0 && afterClose.QueuedSamples == 0, "close stops and clears writer");
        {
            Handle reopened(GENERIC_READ | GENERIC_WRITE);
            Require(reopened.value != INVALID_HANDLE_VALUE, "writer slot released on close");
            Require(Control(reopened.value, ODDLYMIC_IOCTL_START, &request, sizeof(request)) != FALSE, "START after reopen");
            Require(Control(reopened.value, ODDLYMIC_IOCTL_STOP, &request, sizeof(request)) != FALSE, "STOP after reopen");
        }
        puts("PASS: control ABI, read-only enforcement, single writer, malformed requests, idle discard, stop and handle cleanup.");
        return 0;
    } catch (const std::exception&) { return 1; }
}
