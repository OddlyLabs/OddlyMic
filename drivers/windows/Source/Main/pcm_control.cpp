// SPDX-License-Identifier: MS-PL
#include <ntddk.h>
#include <wdmsec.h>
#include "pcm_control.h"
#include "pcm_ring.h"

static PDEVICE_OBJECT controlDevice;
static PDRIVER_DISPATCH originalDispatch[IRP_MJ_MAXIMUM_FUNCTION + 1];
static KSPIN_LOCK stateLock;
static OddlyMicRing ring;
static PFILE_OBJECT writer;
static bool online, started, capturing;
static uint64_t generation;
// Unique security class; this is independent from the audio MEDIA class.
static const GUID securityClass = {0x566cd91e, 0x0471, 0x443a, {0x91,0x38,0x43,0xa9,0x11,0x64,0x9d,0x2b}};

static void ResetLocked() { ring.Clear(); ++generation; }

void OddlyMicOnline(bool value) {
    KIRQL irql;
    KeAcquireSpinLock(&stateLock, &irql);
    online = value;
    if (!value) { capturing = false; started = false; }
    ResetLocked();
    KeReleaseSpinLock(&stateLock, irql);
}

void OddlyMicCapture(bool value) {
    KIRQL irql;
    KeAcquireSpinLock(&stateLock, &irql);
    if (capturing != value) { capturing = value; ResetLocked(); }
    KeReleaseSpinLock(&stateLock, irql);
}

ULONGLONG OddlyMicGeneration() {
    KIRQL irql;
    KeAcquireSpinLock(&stateLock, &irql);
    const auto current = generation;
    KeReleaseSpinLock(&stateLock, irql);
    return current;
}

void OddlyMicRead(PVOID destination, ULONG bytes) {
    // Called from the nonpageable WaveRT position/timer path at <= DISPATCH_LEVEL.
    // Process bounded pieces to limit spin-lock hold time even after a long stall.
    auto output = static_cast<int16_t*>(destination);
    ULONG samples = bytes / sizeof(int16_t);
    while (samples) {
        ULONG part = min(samples, ODDLYMIC_MAX_WRITE_SAMPLES);
        KIRQL irql;
        KeAcquireSpinLock(&stateLock, &irql);
        if (online && started && capturing) ring.Pull(output, part);
        else RtlZeroMemory(output, part * sizeof(int16_t));
        KeReleaseSpinLock(&stateLock, irql);
        output += part;
        samples -= part;
    }
    if (bytes & 1) static_cast<UCHAR*>(destination)[bytes - 1] = 0;
}

void OddlyMicSkip(ULONGLONG bytes) {
    KIRQL irql;
    KeAcquireSpinLock(&stateLock, &irql);
    if (online && started && capturing) {
        ULONGLONG samples = bytes / sizeof(int16_t);
        ULONG available = static_cast<ULONG>(min(samples, ring.count));
        ring.head = (ring.head + available) % ODDLYMIC_CAPACITY_SAMPLES;
        ring.count -= available;
        ring.dropped += available;
        ring.underrun += samples - available;
    }
    KeReleaseSpinLock(&stateLock, irql);
}

static NTSTATUS Complete(PIRP irp, NTSTATUS status, ULONG_PTR bytes = 0) {
    irp->IoStatus.Status = status;
    irp->IoStatus.Information = bytes;
    IoCompleteRequest(irp, IO_NO_INCREMENT);
    return status;
}

static NTSTATUS Dispatch(PDEVICE_OBJECT device, PIRP irp) {
    auto stack = IoGetCurrentIrpStackLocation(irp);
    if (device != controlDevice) return originalDispatch[stack->MajorFunction](device, irp);
    NTSTATUS status = STATUS_INVALID_DEVICE_REQUEST;
    ULONG_PTR bytes = 0;
    KIRQL irql;
    KeAcquireSpinLock(&stateLock, &irql);
    switch (stack->MajorFunction) {
    case IRP_MJ_CREATE:
        // This interface has no namespace. Reject paths below the device.
        if (stack->FileObject->FileName.Length) { status = STATUS_OBJECT_NAME_NOT_FOUND; break; }
        if (stack->Parameters.Create.SecurityContext->DesiredAccess & FILE_WRITE_DATA) {
            if (writer) { status = STATUS_SHARING_VIOLATION; break; }
            writer = stack->FileObject;
            started = false;
            ResetLocked();
        }
        status = STATUS_SUCCESS;
        break;
    case IRP_MJ_CLEANUP:
    case IRP_MJ_CLOSE:
        if (writer == stack->FileObject) {
            writer = nullptr;
            started = false;
            ResetLocked();
        }
        status = STATUS_SUCCESS;
        break;
    case IRP_MJ_WRITE: {
        ULONG length = stack->Parameters.Write.Length;
        if (writer != stack->FileObject) { status = STATUS_ACCESS_DENIED; break; }
        if (!online || !started) { status = STATUS_DEVICE_NOT_READY; break; }
        if (!length || (length & 1) || length > ODDLYMIC_MAX_WRITE_SAMPLES * 2 || !irp->AssociatedIrp.SystemBuffer) {
            status = STATUS_INVALID_BUFFER_SIZE; break;
        }
        if (capturing) ring.Push(static_cast<int16_t*>(irp->AssociatedIrp.SystemBuffer), length / 2);
        else ring.dropped += length / 2;
        bytes = length;
        status = STATUS_SUCCESS;
        break;
    }
    case IRP_MJ_DEVICE_CONTROL: {
        auto& args = stack->Parameters.DeviceIoControl;
        if (args.IoControlCode == ODDLYMIC_IOCTL_QUERY) {
            if (args.InputBufferLength || args.OutputBufferLength < sizeof(OddlyMicStatus)) {
                status = STATUS_BUFFER_TOO_SMALL; break;
            }
            OddlyMicStatus result = {};
            result.Size = sizeof(result); result.Version = ODDLYMIC_ABI_VERSION;
            result.SampleRate = ODDLYMIC_SAMPLE_RATE; result.Channels = 1; result.BitsPerSample = 16;
            result.CapacitySamples = ODDLYMIC_CAPACITY_SAMPLES; result.QueuedSamples = ring.count;
            result.Flags = (online ? ODDLYMIC_FLAG_ONLINE : 0) | (started ? ODDLYMIC_FLAG_STARTED : 0) | (capturing ? ODDLYMIC_FLAG_CAPTURING : 0);
            result.Generation = generation; result.WrittenSamples = ring.written; result.ReadSamples = ring.read;
            result.UnderrunSamples = ring.underrun; result.DroppedSamples = ring.dropped;
            RtlCopyMemory(irp->AssociatedIrp.SystemBuffer, &result, sizeof(result));
            bytes = sizeof(result); status = STATUS_SUCCESS; break;
        }
        if (writer != stack->FileObject) { status = STATUS_ACCESS_DENIED; break; }
        if (args.IoControlCode != ODDLYMIC_IOCTL_START && args.IoControlCode != ODDLYMIC_IOCTL_STOP && args.IoControlCode != ODDLYMIC_IOCTL_RESET) break;
        if (args.InputBufferLength != sizeof(OddlyMicRequest) || args.OutputBufferLength) { status = STATUS_INVALID_BUFFER_SIZE; break; }
        auto request = static_cast<OddlyMicRequest*>(irp->AssociatedIrp.SystemBuffer);
        if (request->Size != sizeof(*request) || request->Version != ODDLYMIC_ABI_VERSION) { status = STATUS_REVISION_MISMATCH; break; }
        if (args.IoControlCode == ODDLYMIC_IOCTL_START) {
            if (!online) { status = STATUS_DEVICE_NOT_READY; break; }
            started = true;
        } else if (args.IoControlCode == ODDLYMIC_IOCTL_STOP) started = false;
        ResetLocked();
        status = STATUS_SUCCESS;
        break;
    }
    default: break;
    }
    KeReleaseSpinLock(&stateLock, irql);
    return Complete(irp, status, bytes);
}

NTSTATUS OddlyMicInitialize(PDRIVER_OBJECT driver) {
    KeInitializeSpinLock(&stateLock);
    UNICODE_STRING name = RTL_CONSTANT_STRING(L"\\Device\\OddlyMicPcm");
    UNICODE_STRING link = RTL_CONSTANT_STRING(L"\\DosDevices\\OddlyMicPcm");
    // Local interactive users can stream without elevating the desktop UI.
    UNICODE_STRING acl = RTL_CONSTANT_STRING(L"D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GRGW;;;IU)");
    NTSTATUS status = IoCreateDeviceSecure(driver, 0, &name, FILE_DEVICE_UNKNOWN,
        FILE_DEVICE_SECURE_OPEN, FALSE, &acl, &securityClass, &controlDevice);
    if (!NT_SUCCESS(status)) return status;
    controlDevice->Flags |= DO_BUFFERED_IO;
    // Never send an unsupported request for the control object into PortCls,
    // which expects an audio device extension. Forward every audio-device IRP.
    for (ULONG code = 0; code <= IRP_MJ_MAXIMUM_FUNCTION; ++code) {
        originalDispatch[code] = driver->MajorFunction[code];
        driver->MajorFunction[code] = Dispatch;
    }
    status = IoCreateSymbolicLink(&link, &name);
    if (!NT_SUCCESS(status)) {
        for (ULONG code = 0; code <= IRP_MJ_MAXIMUM_FUNCTION; ++code) driver->MajorFunction[code] = originalDispatch[code];
        IoDeleteDevice(controlDevice); controlDevice = nullptr;
        return status;
    }
    controlDevice->Flags &= ~DO_DEVICE_INITIALIZING;
    return STATUS_SUCCESS;
}

void OddlyMicShutdown() {
    if (!controlDevice) return;
    UNICODE_STRING link = RTL_CONSTANT_STRING(L"\\DosDevices\\OddlyMicPcm");
    IoDeleteSymbolicLink(&link);
    IoDeleteDevice(controlDevice);
    controlDevice = nullptr;
}
