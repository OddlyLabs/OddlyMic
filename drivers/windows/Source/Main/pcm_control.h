// SPDX-License-Identifier: MS-PL
#pragma once
#include <ntddk.h>
NTSTATUS OddlyMicInitialize(PDRIVER_OBJECT driver);
void OddlyMicShutdown();
void OddlyMicOnline(bool online);
void OddlyMicCapture(bool running);
ULONGLONG OddlyMicGeneration();
void OddlyMicRead(PVOID destination, ULONG bytes);
void OddlyMicSkip(ULONGLONG bytes);
