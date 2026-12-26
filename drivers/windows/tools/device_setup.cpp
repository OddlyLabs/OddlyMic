// SPDX-License-Identifier: MS-PL
// Explicit administrator tool, scoped exclusively to ROOT\OddlyMic.
#include <windows.h>
#include <setupapi.h>
#include <newdev.h>
#include <cfgmgr32.h>
#include <initguid.h>
#include <devguid.h>
#include <stdio.h>
#include <string>
#include <vector>

static const wchar_t HardwareId[] = L"ROOT\\OddlyMic";
struct DeviceSet {
    HDEVINFO handle;
    ~DeviceSet() { if (handle != INVALID_HANDLE_VALUE) SetupDiDestroyDeviceInfoList(handle); }
};
static bool Match(HDEVINFO set, SP_DEVINFO_DATA& device) {
    DWORD type = 0, required = 0;
    std::vector<wchar_t> ids(4096, 0);
    if (!SetupDiGetDeviceRegistryPropertyW(set, &device, SPDRP_HARDWAREID, &type,
        reinterpret_cast<PBYTE>(ids.data()), static_cast<DWORD>(ids.size() * sizeof(wchar_t)), &required) || type != REG_MULTI_SZ) return false;
    ids.back() = 0;
    for (const wchar_t* id = ids.data(); *id; id += wcslen(id) + 1) {
        if (_wcsicmp(id, HardwareId) == 0) return true;
    }
    return false;
}
static bool Remove(HDEVINFO set, SP_DEVINFO_DATA& device) {
    SP_REMOVEDEVICE_PARAMS params = {};
    params.ClassInstallHeader.cbSize = sizeof(SP_CLASSINSTALL_HEADER);
    params.ClassInstallHeader.InstallFunction = DIF_REMOVE;
    params.Scope = DI_REMOVEDEVICE_GLOBAL;
    return SetupDiSetClassInstallParamsW(set, &device, &params.ClassInstallHeader, sizeof(params)) &&
        SetupDiCallClassInstaller(DIF_REMOVE, set, &device);
}
static int Error(const wchar_t* what) {
    fwprintf(stderr, L"%ls failed (Win32 %lu).\n", what, GetLastError()); return 1;
}
int wmain(int argc, wchar_t** argv) {
    if (argc != 2 || (wcscmp(argv[1], L"install") && wcscmp(argv[1], L"remove"))) {
        fwprintf(stderr, L"Usage: OddlyMicDriverSetup.exe install | remove\n"
            L"Use only on a driver test system. Does not change boot policy or certificate trust.\n"); return 2;
    }
    bool install = wcscmp(argv[1], L"install") == 0;
    DeviceSet devices{SetupDiGetClassDevsW(&GUID_DEVCLASS_MEDIA, nullptr, nullptr, 0)};
    if (devices.handle == INVALID_HANDLE_VALUE) return Error(L"Enumerating MEDIA devices");
    SP_DEVINFO_DATA found = {}; found.cbSize = sizeof(found);
    unsigned matches = 0;
    for (DWORD index = 0;; ++index) {
        SP_DEVINFO_DATA candidate = {}; candidate.cbSize = sizeof(candidate);
        if (!SetupDiEnumDeviceInfo(devices.handle, index, &candidate)) {
            if (GetLastError() != ERROR_NO_MORE_ITEMS) return Error(L"Enumerating device instances");
            break;
        }
        if (Match(devices.handle, candidate)) { found = candidate; ++matches; }
    }
    if (matches > 1) {
        fwprintf(stderr, L"Multiple ROOT\\OddlyMic instances exist. Resolve duplicates in Device Manager first.\n"); return 1;
    }
    if (!install) {
        if (!matches) { wprintf(L"No OddlyMic device is installed.\n"); return 0; }
        if (!Remove(devices.handle, found)) return Error(L"Removing OddlyMic device");
        wprintf(L"Removed OddlyMic device. Its driver package remains in Driver Store for rollback.\n"); return 0;
    }
    std::vector<wchar_t> path(32768, 0);
    DWORD length = GetModuleFileNameW(nullptr, path.data(), static_cast<DWORD>(path.size()));
    if (!length || length >= path.size()) return Error(L"Resolving package path");
    std::wstring inf(path.data());
    inf.resize(inf.find_last_of(L"\\/") + 1); inf += L"OddlyMic.inf";
    SP_INF_SIGNER_INFO_W signer = {}; signer.cbSize = sizeof(signer);
    if (!SetupVerifyInfFileW(inf.c_str(), nullptr, &signer)) {
        // SetupAPI returns FALSE for non-WHQL Authenticode packages even when
        // their catalog is valid and its publisher is already trusted.
        // Accept only this documented trust result; all other failures remain fatal.
        DWORD verificationError = GetLastError();
        if (verificationError != ERROR_AUTHENTICODE_TRUSTED_PUBLISHER) {
            fwprintf(stderr, L"Driver package signature is not trusted. Configure the isolated test system before installing.\n");
            SetLastError(verificationError);
            return Error(L"Verifying OddlyMic.inf");
        }
    }
    bool created = false;
    if (!matches) {
        if (!SetupDiCreateDeviceInfoW(devices.handle, L"OddlyMic", &GUID_DEVCLASS_MEDIA,
            L"OddlyMic Microphone", nullptr, DICD_GENERATE_ID, &found)) return Error(L"Creating OddlyMic device");
        // REG_MULTI_SZ requires two trailing nulls.
        const wchar_t ids[] = L"ROOT\\OddlyMic\0";
        if (!SetupDiSetDeviceRegistryPropertyW(devices.handle, &found, SPDRP_HARDWAREID,
            reinterpret_cast<const BYTE*>(ids), sizeof(ids))) return Error(L"Setting OddlyMic hardware ID");
        if (!SetupDiCallClassInstaller(DIF_REGISTERDEVICE, devices.handle, &found)) return Error(L"Registering OddlyMic device");
        created = true;
    }
    BOOL reboot = FALSE;
    if (!UpdateDriverForPlugAndPlayDevicesW(nullptr, HardwareId, inf.c_str(), INSTALLFLAG_FORCE, &reboot)) {
        DWORD error = GetLastError();
        if (created) Remove(devices.handle, found);
        SetLastError(error); return Error(L"Installing OddlyMic package");
    }
    if (reboot) {
        wprintf(L"OddlyMic package installed. Restart the test system before testing; the previous driver may still be loaded.\n");
        return ERROR_SUCCESS_REBOOT_REQUIRED;
    }
    ULONG status = 0, problem = 0;
    CONFIGRET result = CR_FAILURE;
    for (int attempt = 0; attempt < 50; ++attempt) {
        result = CM_Get_DevNode_Status(&status, &problem, found.DevInst, 0);
        if (result == CR_SUCCESS && (status & DN_STARTED)) break;
        Sleep(100);
    }
    if (result != CR_SUCCESS || !(status & DN_STARTED) || (status & DN_HAS_PROBLEM)) {
        fwprintf(stderr, L"OddlyMic did not start: config=%lu status=%lu problem=%lu reboot=%d.\n", result, status, problem, reboot);
        if (created && !reboot) Remove(devices.handle, found);
        return 1;
    }
    wprintf(L"OddlyMic device started. Reboot requested: %d. Run OddlyMic.exe driver-self-test next.\n", reboot);
    return 0;
}
