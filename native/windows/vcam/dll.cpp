// SPDX-License-Identifier: MIT
// The doors of the library: Windows asks here for the camera, and setup registers it here.
#include "common.h"

#include <dshow.h>
#include <string>

std::atomic<long> g_alive{0};
HMODULE g_module = nullptr;

namespace {

class Factory final : public Counted, public IClassFactory {
public:
    explicit Factory(HRESULT (*make)(REFIID, void**)) : make_(make) {}
    COUNTED

    STDMETHODIMP QueryInterface(REFIID iid, void** out) override {
        if (!out) return E_POINTER;
        *out = nullptr;
        if (iid != IID_IUnknown && iid != IID_IClassFactory) return E_NOINTERFACE;
        *out = static_cast<IClassFactory*>(this);
        AddRef();
        return S_OK;
    }
    STDMETHODIMP CreateInstance(IUnknown* outer, REFIID iid, void** out) override {
        if (!out) return E_POINTER;
        *out = nullptr;
        return outer ? CLASS_E_NOAGGREGATION : make_(iid, out);
    }
    STDMETHODIMP LockServer(BOOL on) override {
        g_alive += on ? 1 : -1;
        return S_OK;
    }

private:
    HRESULT (*make_)(REFIID, void**);
};

// Windows 11 has cameras of its own kind, older ones need the filter.
bool windows11() {
    using Ask = LONG(WINAPI*)(OSVERSIONINFOW*);
    OSVERSIONINFOW v{};
    v.dwOSVersionInfoSize = sizeof v;
    auto ask = reinterpret_cast<Ask>(
        reinterpret_cast<void*>(GetProcAddress(GetModuleHandleW(L"ntdll"), "RtlGetVersion")));
    return ask && ask(&v) == 0 && v.dwBuildNumber >= 22000;
}

std::wstring key_of(const GUID& id) {
    wchar_t text[40];
    StringFromGUID2(id, text, 40);
    return std::wstring(L"SOFTWARE\\Classes\\CLSID\\") + text;
}

HRESULT put(const std::wstring& key, const wchar_t* name, const std::wstring& value) {
    return HRESULT_FROM_WIN32(RegSetKeyValueW(HKEY_LOCAL_MACHINE, key.c_str(), name, REG_SZ, value.c_str(),
                                              DWORD((value.size() + 1) * sizeof(wchar_t))));
}

HRESULT put_class(const GUID& id) {
    wchar_t path[MAX_PATH * 4];
    const DWORD n = GetModuleFileNameW(g_module, path, ARRAYSIZE(path));
    if (!n || n >= ARRAYSIZE(path)) return E_FAIL;
    const std::wstring key = key_of(id), in = key + L"\\InprocServer32";
    HRESULT hr = put(key, nullptr, CAMERA_NAME);
    if (SUCCEEDED(hr)) hr = put(in, nullptr, path);
    if (SUCCEEDED(hr)) hr = put(in, L"ThreadingModel", L"Both");
    return hr;
}

HRESULT list_filter(bool on) {
    const HRESULT began = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    HRESULT hr;
    {
        ComPtr<IFilterMapper2> mapper;
        hr = CoCreateInstance(CLSID_FilterMapper2, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&mapper));
        if (SUCCEEDED(hr)) {
            mapper->UnregisterFilter(&CLSID_VideoInputDeviceCategory, nullptr, CLASS_FILTER);
            if (on) {
                const REGPINTYPES type{&MEDIATYPE_Video, &MEDIASUBTYPE_NV12};
                REGFILTERPINS pin{};
                pin.bOutput = TRUE;
                pin.nMediaTypes = 1;
                pin.lpMediaType = &type;
                REGFILTER2 about{};
                about.dwVersion = 1;
                about.dwMerit = MERIT_DO_NOT_USE;
                about.cPins = 1;
                about.rgPins = &pin;
                hr = mapper->RegisterFilter(CLASS_FILTER, CAMERA_NAME, nullptr, &CLSID_VideoInputDeviceCategory,
                                            nullptr, &about);
            }
        }
    }
    if (SUCCEEDED(began)) CoUninitialize();
    return hr;
}

}  // namespace

BOOL APIENTRY DllMain(HMODULE me, DWORD why, LPVOID) {
    if (why == DLL_PROCESS_ATTACH) {
        g_module = me;
        DisableThreadLibraryCalls(me);
    }
    return TRUE;
}

STDAPI DllCanUnloadNow() { return g_alive ? S_FALSE : S_OK; }

STDAPI DllGetClassObject(REFCLSID id, REFIID iid, void** out) {
    if (!out) return E_POINTER;
    *out = nullptr;
    HRESULT (*make)(REFIID, void**) = nullptr;
    if (id == CLASS_SOURCE) make = make_source;
    if (id == CLASS_FILTER) make = make_filter;
    if (!make) return CLASS_E_CLASSNOTAVAILABLE;
    auto* f = new (std::nothrow) Factory(make);
    if (!f) return E_OUTOFMEMORY;
    const HRESULT hr = f->QueryInterface(iid, out);
    f->Release();
    return hr;
}

STDAPI DllUnregisterServer() {
    list_filter(false);
    RegDeleteTreeW(HKEY_LOCAL_MACHINE, key_of(CLASS_FILTER).c_str());
    RegDeleteTreeW(HKEY_LOCAL_MACHINE, key_of(CLASS_SOURCE).c_str());
    return S_OK;
}

STDAPI DllRegisterServer() {
    if (windows11()) return put_class(CLASS_SOURCE);
    const HRESULT hr = put_class(CLASS_FILTER);
    return SUCCEEDED(hr) ? list_filter(true) : hr;
}
