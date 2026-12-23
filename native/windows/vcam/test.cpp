// SPDX-License-Identifier: MIT
// Loads the camera library as an app would, sends it pictures as yfph would, and looks at what
// comes out. Runs on Windows and in Wine: test.exe yfph_vcam.dll
#include "common.h"

#include <dshow.h>
#include <mfapi.h>
#include <mferror.h>
#include <mfidl.h>
#include <cstdio>
#include <cstdlib>

namespace {

#define CHECK(x)                                                    \
    do {                                                            \
        if (!(x)) {                                                 \
            std::printf("FAILED line %d: %s\n", __LINE__, #x);      \
            std::exit(1);                                           \
        }                                                           \
    } while (0)
#define OK(x)                                                       \
    do {                                                            \
        const HRESULT hr_ = (x);                                    \
        if (FAILED(hr_)) {                                          \
            std::printf("FAILED line %d: %s = %08lx\n", __LINE__, #x, (unsigned long)hr_); \
            std::exit(1);                                           \
        }                                                           \
    } while (0)

// Sends a flat 640x360 picture again and again: brightness 200, blue-green colours 90 and 160.
struct Sender {
    HANDLE thread;
    std::atomic<bool> on{true};
    Sender() { thread = CreateThread(nullptr, 0, run, this, 0, nullptr); }
    ~Sender() {
        on = false;
        while (WaitForSingleObject(thread, 20) == WAIT_TIMEOUT) CancelSynchronousIo(thread);
    }
    static DWORD WINAPI run(void* me) {
        auto& on = static_cast<Sender*>(me)->on;
        const uint32_t w = 640, h = 360;
        std::vector<uint8_t> i420(w * h * 3 / 2, uint8_t{200});
        std::fill(i420.begin() + w * h, i420.begin() + w * h * 5 / 4, uint8_t{90});
        std::fill(i420.begin() + w * h * 5 / 4, i420.end(), uint8_t{160});
        const uint32_t head[] = {0x48504659, w, h, uint32_t(i420.size())};
        while (on) {
            HANDLE p = CreateNamedPipeW(L"\\\\.\\pipe\\yfph-cam", PIPE_ACCESS_OUTBOUND, PIPE_TYPE_BYTE | PIPE_WAIT, 8,
                                        1 << 22, 0, 0, nullptr);
            CHECK(p != INVALID_HANDLE_VALUE);
            if (ConnectNamedPipe(p, nullptr) || GetLastError() == ERROR_PIPE_CONNECTED) {
                DWORD n;
                while (on && WriteFile(p, head, sizeof head, &n, nullptr) &&
                       WriteFile(p, i420.data(), DWORD(i420.size()), &n, nullptr)) {
                    Sleep(15);
                }
            }
            CloseHandle(p);
        }
        return 0;
    }
};

using Door = HRESULT(WINAPI*)(REFCLSID, REFIID, void**);
Door door;

template <class T>
ComPtr<T> make(REFGUID id) {
    ComPtr<IClassFactory> f;
    OK(door(id, IID_PPV_ARGS(&f)));
    ComPtr<T> t;
    OK(f->CreateInstance(nullptr, IID_PPV_ARGS(&t)));
    return t;
}

// The other end of a DirectShow connection, which keeps the last picture.
class Sink final : public Counted, public IBaseFilter, public IMemInputPin {
public:
    struct In final : public IPin {
        Sink* s;
        explicit In(Sink* k) : s(k) {}
        STDMETHODIMP QueryInterface(REFIID iid, void** out) override {
            *out = nullptr;
            if (iid == IID_IUnknown || iid == IID_IPin) *out = static_cast<IPin*>(this);
            else if (iid == IID_IMemInputPin) *out = static_cast<IMemInputPin*>(s);
            else return E_NOINTERFACE;
            AddRef();
            return S_OK;
        }
        STDMETHODIMP_(ULONG) AddRef() override { return s->add(); }
        STDMETHODIMP_(ULONG) Release() override { return s->drop(); }
        STDMETHODIMP Connect(IPin*, const AM_MEDIA_TYPE*) override { return E_UNEXPECTED; }
        STDMETHODIMP ReceiveConnection(IPin* p, const AM_MEDIA_TYPE* t) override {
            s->peer = p;
            s->type = t->subtype;
            s->format = *reinterpret_cast<VIDEOINFOHEADER*>(t->pbFormat);
            return S_OK;
        }
        STDMETHODIMP Disconnect() override { return s->peer ? (s->peer.Reset(), S_OK) : S_FALSE; }
        STDMETHODIMP ConnectedTo(IPin** out) override { return s->peer ? s->peer.CopyTo(out) : VFW_E_NOT_CONNECTED; }
        STDMETHODIMP ConnectionMediaType(AM_MEDIA_TYPE*) override { return VFW_E_NOT_CONNECTED; }
        STDMETHODIMP QueryPinInfo(PIN_INFO* o) override {
            o->pFilter = s;
            s->AddRef();
            o->dir = PINDIR_INPUT;
            o->achName[0] = 0;
            return S_OK;
        }
        STDMETHODIMP QueryDirection(PIN_DIRECTION* o) override { return *o = PINDIR_INPUT, S_OK; }
        STDMETHODIMP QueryId(LPWSTR*) override { return E_NOTIMPL; }
        STDMETHODIMP QueryAccept(const AM_MEDIA_TYPE* t) override {
            return s->only == GUID{} || t->subtype == s->only ? S_OK : S_FALSE;
        }
        STDMETHODIMP EnumMediaTypes(IEnumMediaTypes**) override { return E_NOTIMPL; }
        STDMETHODIMP QueryInternalConnections(IPin**, ULONG*) override { return E_NOTIMPL; }
        STDMETHODIMP EndOfStream() override { return S_OK; }
        STDMETHODIMP BeginFlush() override { return S_OK; }
        STDMETHODIMP EndFlush() override { return S_OK; }
        STDMETHODIMP NewSegment(REFERENCE_TIME, REFERENCE_TIME, double) override { return S_OK; }
    };
    In pin{this};
    ComPtr<IPin> peer;
    GUID only{}, type{};
    VIDEOINFOHEADER format{};
    std::vector<uint8_t> last;
    std::atomic<int> count{0};
    HANDLE got = CreateEventW(nullptr, FALSE, FALSE, nullptr);

    COUNTED
    STDMETHODIMP QueryInterface(REFIID iid, void** out) override {
        *out = nullptr;
        if (iid == IID_IUnknown || iid == IID_IBaseFilter || iid == IID_IMediaFilter || iid == IID_IPersist)
            *out = static_cast<IBaseFilter*>(this);
        else return E_NOINTERFACE;
        AddRef();
        return S_OK;
    }
    STDMETHODIMP GetClassID(CLSID*) override { return E_NOTIMPL; }
    STDMETHODIMP Stop() override { return S_OK; }
    STDMETHODIMP Pause() override { return S_OK; }
    STDMETHODIMP Run(REFERENCE_TIME) override { return S_OK; }
    STDMETHODIMP GetState(DWORD, FILTER_STATE* s) override { return *s = State_Running, S_OK; }
    STDMETHODIMP SetSyncSource(IReferenceClock*) override { return S_OK; }
    STDMETHODIMP GetSyncSource(IReferenceClock** c) override { return *c = nullptr, S_OK; }
    STDMETHODIMP EnumPins(IEnumPins**) override { return E_NOTIMPL; }
    STDMETHODIMP FindPin(LPCWSTR, IPin**) override { return E_NOTIMPL; }
    STDMETHODIMP QueryFilterInfo(FILTER_INFO*) override { return E_NOTIMPL; }
    STDMETHODIMP JoinFilterGraph(IFilterGraph*, LPCWSTR) override { return S_OK; }
    STDMETHODIMP QueryVendorInfo(LPWSTR*) override { return E_NOTIMPL; }

    STDMETHODIMP GetAllocator(IMemAllocator**) override { return VFW_E_NO_ALLOCATOR; }
    STDMETHODIMP NotifyAllocator(IMemAllocator*, BOOL) override { return S_OK; }
    STDMETHODIMP GetAllocatorRequirements(ALLOCATOR_PROPERTIES*) override { return E_NOTIMPL; }
    STDMETHODIMP Receive(IMediaSample* s) override {
        BYTE* at;
        s->GetPointer(&at);
        last.assign(at, at + s->GetActualDataLength());
        ++count;
        SetEvent(got);
        return S_OK;
    }
    STDMETHODIMP ReceiveMultiple(IMediaSample**, long, long*) override { return E_NOTIMPL; }
    STDMETHODIMP ReceiveCanBlock() override { return S_FALSE; }
};

void filter() {
    auto f = make<IBaseFilter>(CLASS_FILTER);
    ComPtr<IEnumPins> pins;
    OK(f->EnumPins(&pins));
    ComPtr<IPin> pin, none;
    CHECK(pins->Next(1, &pin, nullptr) == S_OK);
    CHECK(pins->Next(1, &none, nullptr) == S_FALSE);
    ComPtr<IKsPropertySet> props;
    OK(pin.As(&props));
    GUID kind{};
    DWORD n = 0;
    OK(props->Get(AMPROPSETID_Pin, AMPROPERTY_PIN_CATEGORY, nullptr, 0, &kind, sizeof kind, &n));
    CHECK(kind == PIN_CATEGORY_CAPTURE);
    ComPtr<IAMStreamConfig> config;
    OK(pin.As(&config));
    int count = 0, size = 0;
    OK(config->GetNumberOfCapabilities(&count, &size));
    CHECK(count == 15 && size == sizeof(VIDEO_STREAM_CONFIG_CAPS));
    // The app chooses 640x480 YUY2.
    AM_MEDIA_TYPE* chosen = nullptr;
    for (int i = 0; i < count; ++i) {
        VIDEO_STREAM_CONFIG_CAPS caps;
        AM_MEDIA_TYPE* t;
        OK(config->GetStreamCaps(i, &t, reinterpret_cast<BYTE*>(&caps)));
        if (t->subtype == MEDIASUBTYPE_YUY2 && caps.MaxOutputSize.cx == 640 && caps.MaxOutputSize.cy == 480) chosen = t;
    }
    CHECK(chosen);
    OK(config->SetFormat(chosen));
    ComPtr<IEnumMediaTypes> types;
    OK(pin->EnumMediaTypes(&types));
    AM_MEDIA_TYPE* first;
    int all = 0;
    while (types->Next(1, &first, nullptr) == S_OK) {
        if (!all++) CHECK(first->subtype == MEDIASUBTYPE_YUY2 && first->lSampleSize == 640 * 480 * 2);
    }
    CHECK(all == 15);

    auto see = [&](const GUID& only, int w, int h) {
        ComPtr<Sink> sink;
        sink = own(new Sink());
        sink->only = only;
        OK(pin->Connect(&sink->pin, nullptr));
        CHECK(sink->format.bmiHeader.biWidth == w && sink->format.bmiHeader.biHeight == h);
        CHECK(pin->Connect(&sink->pin, nullptr) == VFW_E_ALREADY_CONNECTED);
        OK(f->Pause());
        OK(f->Run(0));
        CHECK(WaitForSingleObject(sink->got, 5000) == WAIT_OBJECT_0);
        // The first picture says that nothing comes yet.
        const uint8_t before = sink->last[0];
        CHECK(before < 40);
        {
            Sender s;
            const int began = sink->count;
            const ULONGLONG t = GetTickCount64();
            Sleep(1500);
            const double rate = (sink->count - began) * 1000.0 / double(GetTickCount64() - t);
            std::printf("  %dx%d: %.1f pictures a second\n", w, h, rate);
            CHECK(rate > 20 && rate < 33);
            OK(f->Stop());
        }
        CHECK(sink->last.size() == size_t(sink->format.bmiHeader.biSizeImage));
        const auto last = sink->last;
        OK(pin->Disconnect());
        CHECK(pin->Disconnect() == S_FALSE);
        OK(sink->pin.Disconnect());
        return last;
    };
    // 16:9 in 4:3: 60 dark rows, then the picture.
    auto a = see(GUID{}, 640, 480);
    CHECK(a[640 * 2 * 20] == 16);
    const uint8_t* mid = &a[640 * 2 * 240 + 200 * 4];
    CHECK(mid[0] == 200 && mid[1] == 90 && mid[2] == 200 && mid[3] == 160);
    OK(config->SetFormat(nullptr));
    auto b = see(MEDIASUBTYPE_NV12, 1920, 1080);
    CHECK(b[0] == 200 && b[1920 * 1080 - 1] == 200 && b[1920 * 1080] == 90 && b[1920 * 1080 * 3 / 2 - 1] == 160);
}


ComPtr<IMFMediaEvent> event(IMFMediaEventGenerator* from, MediaEventType want) {
    // Nobody waits forever in a test.
    for (int i = 0; i < 500; ++i) {
        ComPtr<IMFMediaEvent> e;
        const HRESULT hr = from->GetEvent(MF_EVENT_FLAG_NO_WAIT, &e);
        if (hr == MF_E_NO_EVENTS_AVAILABLE) {
            Sleep(10);
            continue;
        }
        OK(hr);
        MediaEventType t;
        OK(e->GetType(&t));
        if (t == want) return e;
        std::printf("FAILED: event %lu instead of %lu\n", (unsigned long)t, (unsigned long)want);
        std::exit(1);
    }
    std::printf("FAILED: event %lu did not come\n", (unsigned long)want);
    std::exit(1);
}

void source() {
    OK(MFStartup(MF_VERSION, MFSTARTUP_FULL));
    {
        auto a = make<IMFActivate>(CLASS_SOURCE);
        OK(a->SetString(MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME, L"hello"));
        ComPtr<IMFMediaSourceEx> s;
        OK(a->ActivateObject(IID_PPV_ARGS(&s)));
        ComPtr<IMFAttributes> about;
        OK(s->GetSourceAttributes(&about));
        UINT32 len = 0;
        OK(about->GetStringLength(MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME, &len));
        CHECK(len == 5);
        ComPtr<IMFGetService> service;
        OK(s.As(&service));
        ComPtr<IMFPresentationDescriptor> p;
        OK(s->CreatePresentationDescriptor(&p));
        BOOL on;
        ComPtr<IMFStreamDescriptor> d;
        OK(p->GetStreamDescriptorByIndex(0, &on, &d));
        ComPtr<IMFMediaTypeHandler> types;
        OK(d->GetMediaTypeHandler(&types));
        DWORD count = 0;
        OK(types->GetMediaTypeCount(&count));
        CHECK(count == 10);
        ComPtr<IMFMediaType> hd;
        OK(types->GetMediaTypeByIndex(1, &hd));
        OK(types->SetCurrentMediaType(hd.Get()));
        OK(p->SelectStream(0));
        PROPVARIANT now;
        PropVariantInit(&now);
        for (int round = 0; round < 2; ++round) {
            OK(s->Start(p.Get(), nullptr, &now));
            ComPtr<IMFMediaEvent> e = event(s.Get(), round ? MEUpdatedStream : MENewStream);
            PROPVARIANT v;
            PropVariantInit(&v);
            OK(e->GetValue(&v));
            ComPtr<IMFMediaStream> stream;
            OK(v.punkVal->QueryInterface(IID_PPV_ARGS(&stream)));
            PropVariantClear(&v);
            event(s.Get(), MESourceStarted);
            event(stream.Get(), MEStreamStarted);
            Sender sender;
            const ULONGLONG t = GetTickCount64();
            const int N = 45;
            for (int i = 0; i < N; ++i) OK(stream->RequestSample(i == 7 ? about.Get() : nullptr));
            ComPtr<IMFSample> last;
            for (int i = 0; i < N; ++i) {
                e = event(stream.Get(), MEMediaSample);
                OK(e->GetValue(&v));
                OK(v.punkVal->QueryInterface(IID_PPV_ARGS(last.ReleaseAndGetAddressOf())));
                PropVariantClear(&v);
                ComPtr<IUnknown> token;
                CHECK(SUCCEEDED(last->GetUnknown(MFSampleExtension_Token, IID_PPV_ARGS(&token))) == (i == 7));
            }
            const double rate = N * 1000.0 / double(GetTickCount64() - t);
            std::printf("  source: %.1f pictures a second\n", rate);
            CHECK(rate > 20 && rate < 33);
            ComPtr<IMFMediaBuffer> b;
            OK(last->ConvertToContiguousBuffer(&b));
            BYTE* at;
            DWORD size;
            OK(b->Lock(&at, nullptr, &size));
            CHECK(size == 1280 * 720 * 3 / 2);
            CHECK(at[0] == 200 && at[1280 * 720] == 90 && at[1280 * 720 + 1] == 160);
            b->Unlock();
            OK(s->Stop());
            event(s.Get(), MESourceStopped);
            event(stream.Get(), MEStreamStopped);
            CHECK(stream->RequestSample(nullptr) == MF_E_MEDIA_SOURCE_WRONGSTATE);
        }
        OK(s->Shutdown());
        CHECK(s->Shutdown() == MF_E_SHUTDOWN);
        CHECK(s->CreatePresentationDescriptor(&p) == MF_E_SHUTDOWN);
    }
    MFShutdown();
}

}  // namespace

std::atomic<long> g_alive{0};
HMODULE g_module = nullptr;

int wmain(int n, wchar_t** args) {
    std::setvbuf(stdout, nullptr, _IONBF, 0);
    OK(CoInitializeEx(nullptr, COINIT_MULTITHREADED));
    HMODULE lib = LoadLibraryW(n > 1 ? args[1] : L"yfph_vcam.dll");
    CHECK(lib);
    door = reinterpret_cast<Door>(reinterpret_cast<void*>(GetProcAddress(lib, "DllGetClassObject")));
    auto idle = reinterpret_cast<HRESULT(WINAPI*)()>(reinterpret_cast<void*>(GetProcAddress(lib, "DllCanUnloadNow")));
    CHECK(door && idle);
    std::printf("Windows 10 camera\n");
    filter();
    CHECK(idle() == S_OK);
    std::printf("Windows 11 camera\n");
    source();
    CHECK(idle() == S_OK);
    std::printf("All good\n");
    return 0;
}
