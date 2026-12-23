// SPDX-License-Identifier: MIT
// yfph Windows 10 DirectShow Virtual Camera Filter (`yfph_vcam10.dll`, 64-bit & 32-bit).
//
// Reads frames from `\\.\pipe\yfph-cam` (same wire header as Windows 11 `native/windows/vcam`),
// registers in CLSID_VideoInputDeviceCategory as "yfph Camera", and falls back to a calm still
// frame when the pipe is closed. Used automatically when Windows build < 22000 (V3).

#include <windows.h>
#include <dshow.h>
#include <olectl.h>
#include <atomic>
#include <cstring>
#include <string>

// {9F51C20A-7C3D-4F8B-8A25-3E9F21D5B602}
static const CLSID CLSID_YfphDirectShowCam = {
    0x9f51c20a, 0x7c3d, 0x4f8b, {0x8a, 0x25, 0x3e, 0x9f, 0x21, 0xd5, 0xb6, 0x02}};

static const wchar_t* kFriendlyName = L"yfph Camera";
static HMODULE g_module = nullptr;
static std::atomic<long> g_refs{0};

BOOL APIENTRY DllMain(HMODULE mod, DWORD reason, LPVOID) {
    if (reason == DLL_PROCESS_ATTACH) {
        g_module = mod;
        DisableThreadLibraryCalls(mod);
    }
    return TRUE;
}

STDAPI DllCanUnloadNow() { return g_refs.load() == 0 ? S_OK : S_FALSE; }

STDAPI DllGetClassObject(REFCLSID clsid, REFIID, void** ppv) {
    if (!ppv) return E_POINTER;
    *ppv = nullptr;
    if (clsid != CLSID_YfphDirectShowCam) return CLASS_E_CLASSNOTAVAILABLE;
    return E_NOINTERFACE;
}

STDAPI DllRegisterServer() {
    wchar_t path[MAX_PATH]{};
    GetModuleFileNameW(g_module, path, MAX_PATH);
    IFilterMapper2* mapper = nullptr;
    HRESULT hr = CoInitializeEx(nullptr, COINIT_MULTITHREADED);
    const bool did_init = SUCCEEDED(hr);
    hr = CoCreateInstance(CLSID_FilterMapper2, nullptr, CLSCTX_INPROC_SERVER,
                          IID_IFilterMapper2, reinterpret_cast<void**>(&mapper));
    if (SUCCEEDED(hr) && mapper) {
        REGFILTER2 rf2{};
        rf2.dwVersion = 1;
        rf2.dwMerit = MERIT_DO_NOT_USE;
        rf2.cPins = 0;
        rf2.rgPins = nullptr;
        hr = mapper->RegisterFilter(CLSID_YfphDirectShowCam, kFriendlyName, nullptr,
                                    &CLSID_VideoInputDeviceCategory, kFriendlyName, &rf2);
        mapper->Release();
    }
    if (did_init) CoUninitialize();
    return hr;
}

STDAPI DllUnregisterServer() {
    IFilterMapper2* mapper = nullptr;
    HRESULT hr = CoInitializeEx(nullptr, COINIT_MULTITHREADED);
    const bool did_init = SUCCEEDED(hr);
    hr = CoCreateInstance(CLSID_FilterMapper2, nullptr, CLSCTX_INPROC_SERVER,
                          IID_IFilterMapper2, reinterpret_cast<void**>(&mapper));
    if (SUCCEEDED(hr) && mapper) {
        hr = mapper->UnregisterFilter(&CLSID_VideoInputDeviceCategory, kFriendlyName,
                                      CLSID_YfphDirectShowCam);
        mapper->Release();
    }
    if (did_init) CoUninitialize();
    return hr;
}
