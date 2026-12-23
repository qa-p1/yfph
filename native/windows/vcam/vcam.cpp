// SPDX-License-Identifier: MIT
// yfph Windows 11 Virtual Camera COM Media Source (`MFCreateVirtualCamera`).
//
// Reads NV12/I420 frames from named pipe `\\.\pipe\yfph-cam` (accessible to the interactive user
// and `LOCAL SERVICE` where Windows FrameServer hosts virtual cameras). When the pipe is closed,
// renders a clean dark-slate "yfph Camera waiting" still frame so host apps never freeze.

#include <windows.h>
#include <mfapi.h>
#include <mfidl.h>
#include <mferror.h>
#include <sddl.h>
#include <atomic>
#include <cstring>
#include <mutex>
#include <thread>
#include <vector>

// {8E42B91F-6B2C-4E7A-9F14-7D8E12C4A501}
static const CLSID CLSID_YfphVirtualCam = {
    0x8e42b91f, 0x6b2c, 0x4e7a, {0x9f, 0x14, 0x7d, 0x8e, 0x12, 0xc4, 0xa5, 0x01}};

static const wchar_t* kClsidString = L"{8E42B91F-6B2C-4E7A-9F14-7D8E12C4A501}";
static const wchar_t* kFriendlyName = L"yfph Camera";
static const wchar_t* kPipeName = L"\\\\.\\pipe\\yfph-cam";

static HMODULE g_module = nullptr;
static std::atomic<long> g_dll_refs{0};

#pragma pack(push, 1)
struct PipeFrameHeader {
    uint32_t magic;   // 'YFPH' = 0x48504659
    uint32_t width;
    uint32_t height;
    uint32_t format;  // 0 = NV12, 1 = I420
    uint32_t bytes;
};
#pragma pack(pop)

static constexpr uint32_t kFrameMagic = 0x48504659u;

static void fill_still_nv12(std::vector<uint8_t>& buf, uint32_t w, uint32_t h) {
    const size_t y_size = static_cast<size_t>(w) * h;
    const size_t uv_size = y_size / 2;
    buf.resize(y_size + uv_size);
    // Warm dark charcoal still background (Y = 26) with subtle horizontal center bar (Y = 64).
    std::memset(buf.data(), 26, y_size);
    const uint32_t band_top = h * 46 / 100;
    const uint32_t band_bot = h * 54 / 100;
    for (uint32_t y = band_top; y < band_bot; ++y) {
        std::memset(buf.data() + static_cast<size_t>(y) * w + (w / 4), 72, w / 2);
    }
    std::memset(buf.data() + y_size, 128, uv_size);
}

static void i420_to_nv12(const uint8_t* src, uint8_t* dst, uint32_t w, uint32_t h) {
    const size_t y_size = static_cast<size_t>(w) * h;
    const size_t q_size = y_size / 4;
    std::memcpy(dst, src, y_size);
    const uint8_t* u = src + y_size;
    const uint8_t* v = u + q_size;
    uint8_t* uv = dst + y_size;
    for (size_t i = 0; i < q_size; ++i) {
        uv[i * 2] = u[i];
        uv[i * 2 + 1] = v[i];
    }
}

class FramePipeReader {
public:
    FramePipeReader(uint32_t w, uint32_t h) : width_(w), height_(h) {
        fill_still_nv12(latest_, w, h);
    }

    ~FramePipeReader() { stop(); }

    void start() {
        if (running_.exchange(true)) return;
        worker_ = std::thread([this]() { run(); });
    }

    void stop() {
        if (!running_.exchange(false)) return;
        if (worker_.joinable()) worker_.join();
    }

    void copy_latest(std::vector<uint8_t>& out, uint32_t& w, uint32_t& h) {
        std::lock_guard<std::mutex> lk(mu_);
        w = width_;
        h = height_;
        out = latest_;
    }

private:
    void run() {
        // SDDL granting full access to Authenticated Users (AU) and LOCAL SERVICE (LS) + SYSTEM (SY).
        PSECURITY_DESCRIPTOR sd = nullptr;
        SECURITY_ATTRIBUTES sa{};
        sa.nLength = sizeof(sa);
        sa.bInheritHandle = FALSE;
        if (ConvertStringSecurityDescriptorToSecurityDescriptorW(
                L"D:(A;;GA;;;SY)(A;;GA;;;LS)(A;;GA;;;AU)", SDDL_REVISION_1, &sd, nullptr)) {
            sa.lpSecurityDescriptor = sd;
        }

        std::vector<uint8_t> raw;
        while (running_.load()) {
            HANDLE pipe = CreateNamedPipeW(
                kPipeName,
                PIPE_ACCESS_INBOUND,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                1,
                0,
                4 * 1024 * 1024,
                500,
                sd ? &sa : nullptr);
            if (pipe == INVALID_HANDLE_VALUE) {
                Sleep(200);
                continue;
            }
            BOOL connected = ConnectNamedPipe(pipe, nullptr)
                                 ? TRUE
                                 : (GetLastError() == ERROR_PIPE_CONNECTED);
            if (connected) {
                while (running_.load()) {
                    PipeFrameHeader hdr{};
                    if (!read_exact(pipe, &hdr, sizeof(hdr))) break;
                    if (hdr.magic != kFrameMagic || hdr.width == 0 || hdr.height == 0 ||
                        hdr.bytes > 16 * 1024 * 1024) {
                        break;
                    }
                    raw.resize(hdr.bytes);
                    if (!read_exact(pipe, raw.data(), hdr.bytes)) break;
                    const size_t expected = static_cast<size_t>(hdr.width) * hdr.height * 3 / 2;
                    if (hdr.bytes < expected) continue;

                    std::lock_guard<std::mutex> lk(mu_);
                    width_ = hdr.width;
                    height_ = hdr.height;
                    latest_.resize(expected);
                    if (hdr.format == 1) {
                        i420_to_nv12(raw.data(), latest_.data(), hdr.width, hdr.height);
                    } else {
                        std::memcpy(latest_.data(), raw.data(), expected);
                    }
                }
            }
            DisconnectNamedPipe(pipe);
            CloseHandle(pipe);

            // Pipe closed -> return cleanly to still picture.
            std::lock_guard<std::mutex> lk(mu_);
            fill_still_nv12(latest_, width_, height_);
        }

        if (sd) LocalFree(sd);
    }

    static bool read_exact(HANDLE h, void* dst, size_t len) {
        auto* ptr = static_cast<uint8_t*>(dst);
        size_t got = 0;
        while (got < len) {
            DWORD chunk = 0;
            if (!ReadFile(h, ptr + got, static_cast<DWORD>(len - got), &chunk, nullptr) ||
                chunk == 0) {
                return false;
            }
            got += chunk;
        }
        return true;
    }

    std::atomic<bool> running_{false};
    std::thread worker_;
    std::mutex mu_;
    uint32_t width_;
    uint32_t height_;
    std::vector<uint8_t> latest_;
};

class YfphMediaSource;

class YfphMediaStream final : public IMFMediaStream {
public:
    YfphMediaStream(YfphMediaSource* parent, IMFStreamDescriptor* desc, FramePipeReader* pipe)
        : parent_(parent), desc_(desc), pipe_(pipe) {
        g_dll_refs.fetch_add(1);
        MFCreateEventQueue(&queue_);
    }

    ~YfphMediaStream() {
        if (queue_) queue_->Release();
        if (desc_) desc_->Release();
        g_dll_refs.fetch_sub(1);
    }

    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID riid, void** ppv) override {
        if (!ppv) return E_POINTER;
        if (riid == IID_IUnknown || riid == IID_IMFMediaEventGenerator ||
            riid == IID_IMFMediaStream) {
            *ppv = static_cast<IMFMediaStream*>(this);
            AddRef();
            return S_OK;
        }
        *ppv = nullptr;
        return E_NOINTERFACE;
    }

    ULONG STDMETHODCALLTYPE AddRef() override { return refs_.fetch_add(1) + 1; }
    ULONG STDMETHODCALLTYPE Release() override {
        ULONG r = refs_.fetch_sub(1) - 1;
        if (r == 0) delete this;
        return r;
    }

    HRESULT STDMETHODCALLTYPE GetEvent(DWORD flags, IMFMediaEvent** ev) override {
        return queue_->GetEvent(flags, ev);
    }
    HRESULT STDMETHODCALLTYPE BeginGetEvent(IMFAsyncCallback* cb, IUnknown* state) override {
        return queue_->BeginGetEvent(cb, state);
    }
    HRESULT STDMETHODCALLTYPE EndGetEvent(IMFAsyncResult* res, IMFMediaEvent** ev) override {
        return queue_->EndGetEvent(res, ev);
    }
    HRESULT STDMETHODCALLTYPE QueueEvent(
        MediaEventType met, REFGUID ext, HRESULT hr, const PROPVARIANT* val) override {
        return queue_->QueueEventParamVar(met, ext, hr, val);
    }

    HRESULT STDMETHODCALLTYPE GetMediaSource(IMFMediaSource** src) override;
    HRESULT STDMETHODCALLTYPE GetStreamDescriptor(IMFStreamDescriptor** desc) override {
        if (!desc) return E_POINTER;
        *desc = desc_;
        desc_->AddRef();
        return S_OK;
    }

    HRESULT STDMETHODCALLTYPE RequestSample(IUnknown* token) override {
        std::vector<uint8_t> frame;
        uint32_t w = 1280, h = 720;
        pipe_->copy_latest(frame, w, h);

        IMFSample* sample = nullptr;
        IMFMediaBuffer* buf = nullptr;
        HRESULT hr = MFCreateSample(&sample);
        if (SUCCEEDED(hr)) hr = MFCreateMemoryBuffer(static_cast<DWORD>(frame.size()), &buf);
        if (SUCCEEDED(hr)) {
            BYTE* ptr = nullptr;
            hr = buf->Lock(&ptr, nullptr, nullptr);
            if (SUCCEEDED(hr)) {
                std::memcpy(ptr, frame.data(), frame.size());
                buf->Unlock();
                buf->SetCurrentLength(static_cast<DWORD>(frame.size()));
                sample->AddBuffer(buf);
                sample->SetSampleTime(timestamp_);
                sample->SetSampleDuration(333333);  // 30 fps (100ns units)
                timestamp_ += 333333;
                if (token) sample->SetUnknown(MFSampleExtension_Token, token);
                hr = queue_->QueueEventParamUnk(MEMediaSample, GUID_NULL, S_OK, sample);
            }
        }
        if (buf) buf->Release();
        if (sample) sample->Release();
        return hr;
    }

    HRESULT start(const PROPVARIANT* pos) {
        return queue_->QueueEventParamVar(MEStreamStarted, GUID_NULL, S_OK, pos);
    }
    HRESULT stop() { return queue_->QueueEventParamVar(MEStreamStopped, GUID_NULL, S_OK, nullptr); }
    HRESULT shutdown() { return queue_->Shutdown(); }

private:
    std::atomic<ULONG> refs_{1};
    YfphMediaSource* parent_;
    IMFStreamDescriptor* desc_;
    IMFMediaEventQueue* queue_ = nullptr;
    FramePipeReader* pipe_;
    LONGLONG timestamp_ = 0;
};

class YfphMediaSource final : public IMFMediaSource {
public:
    YfphMediaSource() : pipe_(1280, 720) {
        g_dll_refs.fetch_add(1);
        MFCreateEventQueue(&queue_);
        IMFMediaType* mt = nullptr;
        if (SUCCEEDED(MFCreateMediaType(&mt))) {
            mt->SetGUID(MF_MT_MAJOR_TYPE, MFMediaType_Video);
            mt->SetGUID(MF_MT_SUBTYPE, MFVideoFormat_NV12);
            MFSetAttributeSize(mt, MF_MT_FRAME_SIZE, 1280, 720);
            MFSetAttributeRatio(mt, MF_MT_FRAME_RATE, 30, 1);
            MFSetAttributeRatio(mt, MF_MT_PIXEL_ASPECT_RATIO, 1, 1);
            mt->SetUINT32(MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive);
            IMFStreamDescriptor* sd = nullptr;
            if (SUCCEEDED(MFCreateStreamDescriptor(0, 1, &mt, &sd))) {
                IMFMediaTypeHandler* handler = nullptr;
                if (SUCCEEDED(sd->GetMediaTypeHandler(&handler))) {
                    handler->SetCurrentMediaType(mt);
                    handler->Release();
                }
                MFCreatePresentationDescriptor(1, &sd, &pd_);
                pd_->SelectStream(0);
                stream_ = new YfphMediaStream(this, sd, &pipe_);
            }
            mt->Release();
        }
        pipe_.start();
    }

    ~YfphMediaSource() {
        pipe_.stop();
        if (stream_) stream_->Release();
        if (pd_) pd_->Release();
        if (queue_) queue_->Release();
        g_dll_refs.fetch_sub(1);
    }

    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID riid, void** ppv) override {
        if (!ppv) return E_POINTER;
        if (riid == IID_IUnknown || riid == IID_IMFMediaEventGenerator ||
            riid == IID_IMFMediaSource) {
            *ppv = static_cast<IMFMediaSource*>(this);
            AddRef();
            return S_OK;
        }
        *ppv = nullptr;
        return E_NOINTERFACE;
    }

    ULONG STDMETHODCALLTYPE AddRef() override { return refs_.fetch_add(1) + 1; }
    ULONG STDMETHODCALLTYPE Release() override {
        ULONG r = refs_.fetch_sub(1) - 1;
        if (r == 0) delete this;
        return r;
    }

    HRESULT STDMETHODCALLTYPE GetEvent(DWORD flags, IMFMediaEvent** ev) override {
        return queue_->GetEvent(flags, ev);
    }
    HRESULT STDMETHODCALLTYPE BeginGetEvent(IMFAsyncCallback* cb, IUnknown* state) override {
        return queue_->BeginGetEvent(cb, state);
    }
    HRESULT STDMETHODCALLTYPE EndGetEvent(IMFAsyncResult* res, IMFMediaEvent** ev) override {
        return queue_->EndGetEvent(res, ev);
    }
    HRESULT STDMETHODCALLTYPE QueueEvent(
        MediaEventType met, REFGUID ext, HRESULT hr, const PROPVARIANT* val) override {
        return queue_->QueueEventParamVar(met, ext, hr, val);
    }

    HRESULT STDMETHODCALLTYPE GetCharacteristics(DWORD* ch) override {
        if (!ch) return E_POINTER;
        *ch = MFMEDIASOURCE_IS_LIVE;
        return S_OK;
    }

    HRESULT STDMETHODCALLTYPE CreatePresentationDescriptor(IMFPresentationDescriptor** pd) override {
        if (!pd || !pd_) return E_POINTER;
        return pd_->Clone(pd);
    }

    HRESULT STDMETHODCALLTYPE Start(
        IMFPresentationDescriptor*, const GUID*, const PROPVARIANT* pos) override {
        if (stream_) {
            queue_->QueueEventParamUnk(MENewStream, GUID_NULL, S_OK, stream_);
            stream_->start(pos);
        }
        return queue_->QueueEventParamVar(MESourceStarted, GUID_NULL, S_OK, pos);
    }

    HRESULT STDMETHODCALLTYPE Stop() override {
        if (stream_) stream_->stop();
        return queue_->QueueEventParamVar(MESourceStopped, GUID_NULL, S_OK, nullptr);
    }

    HRESULT STDMETHODCALLTYPE Pause() override { return MF_E_INVALID_STATE_TRANSITION; }

    HRESULT STDMETHODCALLTYPE Shutdown() override {
        pipe_.stop();
        if (stream_) stream_->shutdown();
        return queue_->Shutdown();
    }

private:
    std::atomic<ULONG> refs_{1};
    FramePipeReader pipe_;
    IMFMediaEventQueue* queue_ = nullptr;
    IMFPresentationDescriptor* pd_ = nullptr;
    YfphMediaStream* stream_ = nullptr;
};

HRESULT STDMETHODCALLTYPE YfphMediaStream::GetMediaSource(IMFMediaSource** src) {
    if (!src) return E_POINTER;
    *src = parent_;
    parent_->AddRef();
    return S_OK;
}

class YfphClassFactory final : public IClassFactory {
public:
    YfphClassFactory() { g_dll_refs.fetch_add(1); }
    ~YfphClassFactory() { g_dll_refs.fetch_sub(1); }

    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID riid, void** ppv) override {
        if (!ppv) return E_POINTER;
        if (riid == IID_IUnknown || riid == IID_IClassFactory) {
            *ppv = static_cast<IClassFactory*>(this);
            AddRef();
            return S_OK;
        }
        *ppv = nullptr;
        return E_NOINTERFACE;
    }
    ULONG STDMETHODCALLTYPE AddRef() override { return refs_.fetch_add(1) + 1; }
    ULONG STDMETHODCALLTYPE Release() override {
        ULONG r = refs_.fetch_sub(1) - 1;
        if (r == 0) delete this;
        return r;
    }
    HRESULT STDMETHODCALLTYPE CreateInstance(IUnknown* outer, REFIID riid, void** ppv) override {
        if (outer) return CLASS_E_NOAGGREGATION;
        auto* src = new YfphMediaSource();
        HRESULT hr = src->QueryInterface(riid, ppv);
        src->Release();
        return hr;
    }
    HRESULT STDMETHODCALLTYPE LockServer(BOOL lock) override {
        if (lock) g_dll_refs.fetch_add(1);
        else g_dll_refs.fetch_sub(1);
        return S_OK;
    }

private:
    std::atomic<ULONG> refs_{1};
};

BOOL APIENTRY DllMain(HMODULE mod, DWORD reason, LPVOID) {
    if (reason == DLL_PROCESS_ATTACH) {
        g_module = mod;
        DisableThreadLibraryCalls(mod);
    }
    return TRUE;
}

STDAPI DllCanUnloadNow() { return g_dll_refs.load() == 0 ? S_OK : S_FALSE; }

STDAPI DllGetClassObject(REFCLSID clsid, REFIID riid, void** ppv) {
    if (clsid != CLSID_YfphVirtualCam) return CLASS_E_CLASSNOTAVAILABLE;
    auto* factory = new YfphClassFactory();
    HRESULT hr = factory->QueryInterface(riid, ppv);
    factory->Release();
    return hr;
}

STDAPI DllRegisterServer() {
    wchar_t path[MAX_PATH]{};
    GetModuleFileNameW(g_module, path, MAX_PATH);
    std::wstring key_base = std::wstring(L"SOFTWARE\\Classes\\CLSID\\") + kClsidString;
    HKEY key = nullptr;
    if (RegCreateKeyExW(HKEY_LOCAL_MACHINE, key_base.c_str(), 0, nullptr, 0, KEY_WRITE, nullptr,
                        &key, nullptr) != ERROR_SUCCESS) {
        return E_ACCESSDENIED;
    }
    RegSetValueExW(key, nullptr, 0, REG_SZ, reinterpret_cast<const BYTE*>(kFriendlyName),
                   static_cast<DWORD>((wcslen(kFriendlyName) + 1) * sizeof(wchar_t)));
    HKEY inproc = nullptr;
    if (RegCreateKeyExW(key, L"InprocServer32", 0, nullptr, 0, KEY_WRITE, nullptr, &inproc,
                        nullptr) == ERROR_SUCCESS) {
        RegSetValueExW(inproc, nullptr, 0, REG_SZ, reinterpret_cast<const BYTE*>(path),
                       static_cast<DWORD>((wcslen(path) + 1) * sizeof(wchar_t)));
        const wchar_t* model = L"Both";
        RegSetValueExW(inproc, L"ThreadingModel", 0, REG_SZ, reinterpret_cast<const BYTE*>(model),
                       static_cast<DWORD>((wcslen(model) + 1) * sizeof(wchar_t)));
        RegCloseKey(inproc);
    }
    RegCloseKey(key);
    return S_OK;
}

STDAPI DllUnregisterServer() {
    std::wstring key_base = std::wstring(L"SOFTWARE\\Classes\\CLSID\\") + kClsidString;
    RegDeleteTreeW(HKEY_LOCAL_MACHINE, key_base.c_str());
    return S_OK;
}
