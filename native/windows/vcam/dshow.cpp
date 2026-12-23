// SPDX-License-Identifier: MIT
// The camera for Windows 10: a DirectShow source with one pin, loaded by each app that uses it.
#include "frames.h"

#include <dshow.h>
#include <dvdmedia.h>
#include <algorithm>
#include <cstring>
#include <new>

namespace {

constexpr GUID ANY{};
constexpr REFERENCE_TIME SECOND = 10'000'000;
const GUID KIND_I420 = {MAKEFOURCC('I', '4', '2', '0'), 0x0000, 0x0010, {0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71}};

struct Kind {
    const GUID* id;
    DWORD code;
    WORD bits;
};
const Kind KINDS[] = {
    {&MEDIASUBTYPE_NV12, MAKEFOURCC('N', 'V', '1', '2'), 12},
    {&MEDIASUBTYPE_YUY2, MAKEFOURCC('Y', 'U', 'Y', '2'), 16},
    {&KIND_I420, MAKEFOURCC('I', '4', '2', '0'), 12},
};
constexpr int TYPES = int(ARRAYSIZE(SIZES) * ARRAYSIZE(KINDS));

void clear(AM_MEDIA_TYPE& t) {
    if (t.pbFormat) CoTaskMemFree(t.pbFormat);
    if (t.pUnk) t.pUnk->Release();
    t = AM_MEDIA_TYPE{};
}

HRESULT copy(AM_MEDIA_TYPE& to, const AM_MEDIA_TYPE& from) {
    to = from;
    to.pbFormat = nullptr;
    if (from.cbFormat) {
        to.pbFormat = static_cast<BYTE*>(CoTaskMemAlloc(from.cbFormat));
        if (!to.pbFormat) {
            to.cbFormat = 0;
            to.pUnk = nullptr;
            return E_OUTOFMEMORY;
        }
        std::memcpy(to.pbFormat, from.pbFormat, from.cbFormat);
    }
    if (to.pUnk) to.pUnk->AddRef();
    return S_OK;
}

HRESULT make_type(int n, AM_MEDIA_TYPE& t, REFERENCE_TIME each = SECOND / 30) {
    const Kind& kind = KINDS[n % ARRAYSIZE(KINDS)];
    const Size size = SIZES[n / ARRAYSIZE(KINDS)];
    auto* v = static_cast<VIDEOINFOHEADER*>(CoTaskMemAlloc(sizeof(VIDEOINFOHEADER)));
    if (!v) return E_OUTOFMEMORY;
    *v = VIDEOINFOHEADER{};
    v->bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
    v->bmiHeader.biWidth = LONG(size.w);
    v->bmiHeader.biHeight = LONG(size.h);
    v->bmiHeader.biPlanes = 1;
    v->bmiHeader.biBitCount = kind.bits;
    v->bmiHeader.biCompression = kind.code;
    v->bmiHeader.biSizeImage = size.w * size.h * kind.bits / 8;
    v->AvgTimePerFrame = each;
    v->dwBitRate = DWORD(std::min<uint64_t>(MAXDWORD, uint64_t(v->bmiHeader.biSizeImage) * 8 * SECOND / each));
    t = AM_MEDIA_TYPE{};
    t.majortype = MEDIATYPE_Video;
    t.subtype = *kind.id;
    t.bFixedSizeSamples = TRUE;
    t.lSampleSize = v->bmiHeader.biSizeImage;
    t.formattype = FORMAT_VideoInfo;
    t.cbFormat = sizeof(VIDEOINFOHEADER);
    t.pbFormat = reinterpret_cast<BYTE*>(v);
    return S_OK;
}

const VIDEOINFOHEADER* video(const AM_MEDIA_TYPE& t) {
    if (t.majortype != MEDIATYPE_Video || t.formattype != FORMAT_VideoInfo || !t.pbFormat ||
        t.cbFormat < sizeof(VIDEOINFOHEADER)) {
        return nullptr;
    }
    return reinterpret_cast<const VIDEOINFOHEADER*>(t.pbFormat);
}

// Which of our types this is, or -1.
int which(const AM_MEDIA_TYPE& t) {
    const auto* v = video(t);
    if (!v) return -1;
    for (int n = 0; n < TYPES; ++n) {
        const Size s = SIZES[n / ARRAYSIZE(KINDS)];
        if (t.subtype == *KINDS[n % ARRAYSIZE(KINDS)].id && v->bmiHeader.biWidth == LONG(s.w) &&
            std::abs(v->bmiHeader.biHeight) == LONG(s.h)) {
            return n;
        }
    }
    return -1;
}

REFERENCE_TIME each_of(const AM_MEDIA_TYPE& t) {
    const auto* v = video(t);
    const REFERENCE_TIME e = v ? v->AvgTimePerFrame : 0;
    return e > 0 ? std::clamp<REFERENCE_TIME>(e, SECOND / 60, SECOND / 5) : SECOND / 30;
}

class Filter;

class Types final : public Counted, public IEnumMediaTypes {
public:
    // `first` is the type that the app chose, which goes before the others.
    Types(int first, REFERENCE_TIME each, int at) : first_(first), each_(each), at_(at) {}
    COUNTED

    STDMETHODIMP QueryInterface(REFIID iid, void** out) override {
        if (!out) return E_POINTER;
        *out = nullptr;
        if (iid != IID_IUnknown && iid != IID_IEnumMediaTypes) return E_NOINTERFACE;
        *out = static_cast<IEnumMediaTypes*>(this);
        AddRef();
        return S_OK;
    }
    STDMETHODIMP Next(ULONG n, AM_MEDIA_TYPE** out, ULONG* got) override {
        if (!out || (n > 1 && !got)) return E_POINTER;
        ULONG i = 0;
        for (; i < n && at_ < TYPES; ++i) {
            auto* t = static_cast<AM_MEDIA_TYPE*>(CoTaskMemAlloc(sizeof(AM_MEDIA_TYPE)));
            if (!t || FAILED(make_type(at(at_), *t, at_ == 0 ? each_ : SECOND / 30))) {
                CoTaskMemFree(t);
                break;
            }
            out[i] = t;
            ++at_;
        }
        if (got) *got = i;
        return i == n ? S_OK : S_FALSE;
    }
    STDMETHODIMP Skip(ULONG n) override {
        at_ = int(std::min<uint64_t>(TYPES, uint64_t(at_) + n));
        return at_ < TYPES ? S_OK : S_FALSE;
    }
    STDMETHODIMP Reset() override {
        at_ = 0;
        return S_OK;
    }
    STDMETHODIMP Clone(IEnumMediaTypes** out) override {
        if (!out) return E_POINTER;
        *out = new (std::nothrow) Types(first_, each_, at_);
        return *out ? S_OK : E_OUTOFMEMORY;
    }

private:
    int at(int n) const { return n == 0 ? first_ : (n <= first_ ? n - 1 : n); }
    int first_;
    REFERENCE_TIME each_;
    int at_;
};

// The pin is a part of the filter: holding it holds the filter.
class Pin final : public IPin, public IAMStreamConfig, public IKsPropertySet, public IQualityControl {
public:
    explicit Pin(Filter* f) : f_(f) { make_type(0, chosen_); }
    ~Pin() {
        Disconnect();
        clear(chosen_);
    }
    void halt();
    HRESULT begin();
    HRESULT unhook();

    STDMETHODIMP QueryInterface(REFIID iid, void** out) override;
    STDMETHODIMP_(ULONG) AddRef() override;
    STDMETHODIMP_(ULONG) Release() override;

    STDMETHODIMP Connect(IPin* to, const AM_MEDIA_TYPE* want) override;
    STDMETHODIMP ReceiveConnection(IPin*, const AM_MEDIA_TYPE*) override { return E_UNEXPECTED; }
    STDMETHODIMP Disconnect() override;
    STDMETHODIMP ConnectedTo(IPin** out) override {
        if (!out) return E_POINTER;
        *out = nullptr;
        if (!peer_) return VFW_E_NOT_CONNECTED;
        return peer_.CopyTo(out);
    }
    STDMETHODIMP ConnectionMediaType(AM_MEDIA_TYPE* out) override {
        if (!out) return E_POINTER;
        *out = AM_MEDIA_TYPE{};
        return peer_ ? copy(*out, type_) : VFW_E_NOT_CONNECTED;
    }
    STDMETHODIMP QueryPinInfo(PIN_INFO* out) override;
    STDMETHODIMP QueryDirection(PIN_DIRECTION* out) override {
        if (!out) return E_POINTER;
        *out = PINDIR_OUTPUT;
        return S_OK;
    }
    STDMETHODIMP QueryId(LPWSTR* out) override {
        if (!out) return E_POINTER;
        *out = static_cast<LPWSTR>(CoTaskMemAlloc(sizeof NAME));
        if (!*out) return E_OUTOFMEMORY;
        std::memcpy(*out, NAME, sizeof NAME);
        return S_OK;
    }
    STDMETHODIMP QueryAccept(const AM_MEDIA_TYPE* t) override {
        if (!t) return E_POINTER;
        return which(*t) >= 0 ? S_OK : S_FALSE;
    }
    STDMETHODIMP EnumMediaTypes(IEnumMediaTypes** out) override {
        if (!out) return E_POINTER;
        *out = new (std::nothrow) Types(which(chosen_), each_of(chosen_), 0);
        return *out ? S_OK : E_OUTOFMEMORY;
    }
    STDMETHODIMP QueryInternalConnections(IPin**, ULONG*) override { return E_NOTIMPL; }
    STDMETHODIMP EndOfStream() override { return E_UNEXPECTED; }
    STDMETHODIMP BeginFlush() override { return E_UNEXPECTED; }
    STDMETHODIMP EndFlush() override { return E_UNEXPECTED; }
    STDMETHODIMP NewSegment(REFERENCE_TIME, REFERENCE_TIME, double) override { return S_OK; }

    STDMETHODIMP SetFormat(AM_MEDIA_TYPE* t) override;
    STDMETHODIMP GetFormat(AM_MEDIA_TYPE** out) override {
        if (!out) return E_POINTER;
        *out = static_cast<AM_MEDIA_TYPE*>(CoTaskMemAlloc(sizeof(AM_MEDIA_TYPE)));
        return *out ? copy(**out, peer_ ? type_ : chosen_) : E_OUTOFMEMORY;
    }
    STDMETHODIMP GetNumberOfCapabilities(int* n, int* size) override {
        if (!n || !size) return E_POINTER;
        *n = TYPES;
        *size = sizeof(VIDEO_STREAM_CONFIG_CAPS);
        return S_OK;
    }
    STDMETHODIMP GetStreamCaps(int n, AM_MEDIA_TYPE** out, BYTE* caps) override;

    STDMETHODIMP Set(REFGUID, DWORD, void*, DWORD, void*, DWORD) override { return E_NOTIMPL; }
    STDMETHODIMP Get(REFGUID set, DWORD id, void*, DWORD, void* data, DWORD size, DWORD* got) override {
        if (set != AMPROPSETID_Pin) return E_PROP_SET_UNSUPPORTED;
        if (id != AMPROPERTY_PIN_CATEGORY) return E_PROP_ID_UNSUPPORTED;
        if (!data && !got) return E_POINTER;
        if (got) *got = sizeof(GUID);
        if (!data) return S_OK;
        if (size < sizeof(GUID)) return E_UNEXPECTED;
        *static_cast<GUID*>(data) = PIN_CATEGORY_CAPTURE;
        return S_OK;
    }
    STDMETHODIMP QuerySupported(REFGUID set, DWORD id, DWORD* can) override {
        if (set != AMPROPSETID_Pin) return E_PROP_SET_UNSUPPORTED;
        if (id != AMPROPERTY_PIN_CATEGORY) return E_PROP_ID_UNSUPPORTED;
        if (can) *can = KSPROPERTY_SUPPORT_GET;
        return S_OK;
    }

    STDMETHODIMP Notify(IBaseFilter*, Quality) override { return S_OK; }
    STDMETHODIMP SetSink(IQualityControl*) override { return S_OK; }

private:
    static constexpr WCHAR NAME[] = L"Capture";
    HRESULT join(IPin* to, const AM_MEDIA_TYPE& t);
    HRESULT buffers(IMemInputPin* in);
    static DWORD WINAPI run(void* me);
    void send();
    void paint(BYTE* to);

    Filter* f_;
    AM_MEDIA_TYPE chosen_{};
    AM_MEDIA_TYPE type_{};
    ComPtr<IPin> peer_;
    ComPtr<IMemInputPin> in_;
    ComPtr<IMemAllocator> pool_;
    Frames frames_;
    std::vector<uint8_t> nv12_;
    HANDLE thread_ = nullptr;
    std::atomic<bool> on_{false};
};

class Pins final : public Counted, public IEnumPins {
public:
    Pins(IPin* pin, bool done) : pin_(pin), done_(done) {}
    COUNTED

    STDMETHODIMP QueryInterface(REFIID iid, void** out) override {
        if (!out) return E_POINTER;
        *out = nullptr;
        if (iid != IID_IUnknown && iid != IID_IEnumPins) return E_NOINTERFACE;
        *out = static_cast<IEnumPins*>(this);
        AddRef();
        return S_OK;
    }
    STDMETHODIMP Next(ULONG n, IPin** out, ULONG* got) override {
        if (!out || (n > 1 && !got)) return E_POINTER;
        const ULONG give = n && !done_ ? 1 : 0;
        if (give) {
            pin_.CopyTo(out);
            done_ = true;
        }
        if (got) *got = give;
        return give == n ? S_OK : S_FALSE;
    }
    STDMETHODIMP Skip(ULONG n) override {
        const bool all = n <= (done_ ? 0u : 1u);
        if (n) done_ = true;
        return all ? S_OK : S_FALSE;
    }
    STDMETHODIMP Reset() override {
        done_ = false;
        return S_OK;
    }
    STDMETHODIMP Clone(IEnumPins** out) override {
        if (!out) return E_POINTER;
        *out = new (std::nothrow) Pins(pin_.Get(), done_);
        return *out ? S_OK : E_OUTOFMEMORY;
    }

private:
    ComPtr<IPin> pin_;
    bool done_;
};

class Filter final : public Counted, public IBaseFilter, public IAMFilterMiscFlags {
public:
    Filter() : pin(this) {}
    COUNTED

    STDMETHODIMP QueryInterface(REFIID iid, void** out) override {
        if (!out) return E_POINTER;
        *out = nullptr;
        if (iid == IID_IUnknown || iid == IID_IPersist || iid == IID_IMediaFilter || iid == IID_IBaseFilter) {
            *out = static_cast<IBaseFilter*>(this);
        } else if (iid == IID_IAMFilterMiscFlags) {
            *out = static_cast<IAMFilterMiscFlags*>(this);
        } else {
            return E_NOINTERFACE;
        }
        AddRef();
        return S_OK;
    }
    STDMETHODIMP GetClassID(CLSID* out) override {
        if (!out) return E_POINTER;
        *out = CLASS_FILTER;
        return S_OK;
    }
    STDMETHODIMP Stop() override {
        pin.halt();
        state = State_Stopped;
        return S_OK;
    }
    STDMETHODIMP Pause() override {
        const HRESULT hr = state == State_Stopped ? pin.begin() : S_OK;
        if (SUCCEEDED(hr)) state = State_Paused;
        return hr;
    }
    STDMETHODIMP Run(REFERENCE_TIME start) override {
        if (state == State_Stopped) {
            const HRESULT hr = Pause();
            if (FAILED(hr)) return hr;
        }
        began = start;
        state = State_Running;
        return S_OK;
    }
    STDMETHODIMP GetState(DWORD, FILTER_STATE* out) override {
        if (!out) return E_POINTER;
        *out = state;
        // A camera has nothing to show before it runs.
        return state == State_Paused ? VFW_S_CANT_CUE : S_OK;
    }
    STDMETHODIMP SetSyncSource(IReferenceClock* c) override {
        Lock l(lock);
        clock = c;
        return S_OK;
    }
    STDMETHODIMP GetSyncSource(IReferenceClock** out) override {
        if (!out) return E_POINTER;
        Lock l(lock);
        *out = nullptr;
        return clock ? clock.CopyTo(out) : S_OK;
    }
    STDMETHODIMP EnumPins(IEnumPins** out) override {
        if (!out) return E_POINTER;
        *out = new (std::nothrow) Pins(&pin, false);
        return *out ? S_OK : E_OUTOFMEMORY;
    }
    STDMETHODIMP FindPin(LPCWSTR id, IPin** out) override {
        if (!id || !out) return E_POINTER;
        *out = nullptr;
        if (wcscmp(id, L"Capture") != 0) return VFW_E_NOT_FOUND;
        return static_cast<IPin*>(&pin)->QueryInterface(IID_PPV_ARGS(out));
    }
    STDMETHODIMP QueryFilterInfo(FILTER_INFO* out) override {
        if (!out) return E_POINTER;
        lstrcpynW(out->achName, name, ARRAYSIZE(out->achName));
        out->pGraph = graph;
        if (graph) graph->AddRef();
        return S_OK;
    }
    STDMETHODIMP JoinFilterGraph(IFilterGraph* g, LPCWSTR n) override {
        // The graph holds us, so holding it as well would keep both forever.
        graph = g;
        lstrcpynW(name, n ? n : L"", ARRAYSIZE(name));
        return S_OK;
    }
    STDMETHODIMP QueryVendorInfo(LPWSTR*) override { return E_NOTIMPL; }
    STDMETHODIMP_(ULONG) GetMiscFlags() override { return AM_FILTER_MISC_FLAGS_IS_SOURCE; }

    // The time since the graph began, for the stamp of a picture.
    bool now(REFERENCE_TIME& t) {
        ComPtr<IReferenceClock> c;
        {
            Lock l(lock);
            c = clock;
        }
        if (!c || FAILED(c->GetTime(&t))) return false;
        t = std::max<REFERENCE_TIME>(0, t - began);
        return true;
    }

    std::atomic<FILTER_STATE> state{State_Stopped};
    std::atomic<REFERENCE_TIME> began{0};
    Pin pin;

private:
    SRWLOCK lock = SRWLOCK_INIT;
    ComPtr<IReferenceClock> clock;
    IFilterGraph* graph = nullptr;
    WCHAR name[128] = L"";
};

STDMETHODIMP Pin::QueryInterface(REFIID iid, void** out) {
    if (!out) return E_POINTER;
    *out = nullptr;
    if (iid == IID_IUnknown || iid == IID_IPin) {
        *out = static_cast<IPin*>(this);
    } else if (iid == IID_IAMStreamConfig) {
        *out = static_cast<IAMStreamConfig*>(this);
    } else if (iid == IID_IKsPropertySet) {
        *out = static_cast<IKsPropertySet*>(this);
    } else if (iid == IID_IQualityControl) {
        *out = static_cast<IQualityControl*>(this);
    } else {
        return E_NOINTERFACE;
    }
    AddRef();
    return S_OK;
}
STDMETHODIMP_(ULONG) Pin::AddRef() { return f_->AddRef(); }
STDMETHODIMP_(ULONG) Pin::Release() { return f_->Release(); }

STDMETHODIMP Pin::QueryPinInfo(PIN_INFO* out) {
    if (!out) return E_POINTER;
    out->pFilter = f_;
    f_->AddRef();
    out->dir = PINDIR_OUTPUT;
    lstrcpynW(out->achName, NAME, ARRAYSIZE(out->achName));
    return S_OK;
}

STDMETHODIMP Pin::Connect(IPin* to, const AM_MEDIA_TYPE* want) {
    if (!to) return E_POINTER;
    if (peer_) return VFW_E_ALREADY_CONNECTED;
    if (f_->state != State_Stopped) return VFW_E_NOT_STOPPED;
    HRESULT last = VFW_E_NO_ACCEPTABLE_TYPES;
    // A type can be given in full, or only in part as a wish.
    if (want && which(*want) >= 0) return join(to, *want);
    const int first = which(chosen_);
    for (int n = 0; n < TYPES; ++n) {
        const int id = n == 0 ? first : (n <= first ? n - 1 : n);
        AM_MEDIA_TYPE t{};
        if (FAILED(make_type(id, t, n == 0 ? each_of(chosen_) : SECOND / 30))) return E_OUTOFMEMORY;
        const bool fits = !want || ((want->majortype == ANY || want->majortype == t.majortype) &&
                                    (want->subtype == ANY || want->subtype == t.subtype) &&
                                    (want->formattype == ANY || want->formattype == t.formattype) &&
                                    !want->cbFormat);
        const HRESULT hr = fits ? join(to, t) : last;
        clear(t);
        if (SUCCEEDED(hr)) return hr;
        if (fits) last = hr;
    }
    return last;
}

HRESULT Pin::join(IPin* to, const AM_MEDIA_TYPE& t) {
    ComPtr<IMemInputPin> in;
    HRESULT hr = to->QueryInterface(IID_PPV_ARGS(&in));
    if (FAILED(hr)) return VFW_E_NO_TRANSPORT;
    hr = to->QueryAccept(&t);
    if (hr != S_OK) return VFW_E_TYPE_NOT_ACCEPTED;
    AM_MEDIA_TYPE mine{};
    hr = copy(mine, t);
    if (FAILED(hr)) return hr;
    // The other side may ask us about the connection while it is made.
    peer_ = to;
    type_ = mine;
    hr = to->ReceiveConnection(this, &type_);
    if (SUCCEEDED(hr)) {
        hr = buffers(in.Get());
        if (FAILED(hr)) to->Disconnect();
    }
    if (FAILED(hr)) {
        peer_.Reset();
        pool_.Reset();
        clear(type_);
        return hr;
    }
    in_ = in;
    return S_OK;
}

HRESULT Pin::buffers(IMemInputPin* in) {
    ALLOCATOR_PROPERTIES want{};
    in->GetAllocatorRequirements(&want);
    want.cBuffers = std::max<long>(want.cBuffers, 3);
    want.cbBuffer = std::max<long>(want.cbBuffer, long(video(type_)->bmiHeader.biSizeImage));
    want.cbAlign = std::max<long>(want.cbAlign, 1);
    const auto try_it = [&](IMemAllocator* a) {
        ALLOCATOR_PROPERTIES got{};
        HRESULT hr = a->SetProperties(&want, &got);
        if (SUCCEEDED(hr) && (got.cBuffers < 1 || got.cbBuffer < want.cbBuffer)) hr = E_FAIL;
        if (SUCCEEDED(hr)) hr = in->NotifyAllocator(a, FALSE);
        if (SUCCEEDED(hr)) pool_ = a;
        return hr;
    };
    ComPtr<IMemAllocator> a;
    if (SUCCEEDED(in->GetAllocator(&a)) && SUCCEEDED(try_it(a.Get()))) return S_OK;
    const HRESULT hr = CoCreateInstance(CLSID_MemoryAllocator, nullptr, CLSCTX_INPROC_SERVER,
                                        IID_PPV_ARGS(a.ReleaseAndGetAddressOf()));
    return FAILED(hr) ? hr : try_it(a.Get());
}

STDMETHODIMP Pin::Disconnect() {
    if (thread_) return VFW_E_NOT_STOPPED;
    if (!peer_) return S_FALSE;
    peer_.Reset();
    in_.Reset();
    pool_.Reset();
    clear(type_);
    return S_OK;
}

STDMETHODIMP Pin::SetFormat(AM_MEDIA_TYPE* t) {
    if (f_->state != State_Stopped) return VFW_E_NOT_STOPPED;
    const int n = t ? which(*t) : 0;
    if (n < 0) return VFW_E_INVALIDMEDIATYPE;
    AM_MEDIA_TYPE next{};
    const HRESULT hr = make_type(n, next, t ? each_of(*t) : SECOND / 30);
    if (FAILED(hr)) return hr;
    clear(chosen_);
    chosen_ = next;
    if (!peer_) return S_OK;
    // Connected already: the graph makes the connection again with the new type.
    if (peer_->QueryAccept(&chosen_) != S_OK) return VFW_E_INVALIDMEDIATYPE;
    FILTER_INFO about{};
    f_->QueryFilterInfo(&about);
    if (!about.pGraph) return VFW_E_NOT_IN_GRAPH;
    const HRESULT again = about.pGraph->Reconnect(this);
    about.pGraph->Release();
    return again;
}

STDMETHODIMP Pin::GetStreamCaps(int n, AM_MEDIA_TYPE** out, BYTE* caps) {
    if (!out || !caps) return E_POINTER;
    if (n < 0) return E_INVALIDARG;
    if (n >= TYPES) return S_FALSE;
    auto* t = static_cast<AM_MEDIA_TYPE*>(CoTaskMemAlloc(sizeof(AM_MEDIA_TYPE)));
    if (!t) return E_OUTOFMEMORY;
    if (FAILED(make_type(n, *t))) {
        CoTaskMemFree(t);
        return E_OUTOFMEMORY;
    }
    const SIZE size{video(*t)->bmiHeader.biWidth, video(*t)->bmiHeader.biHeight};
    auto& c = *reinterpret_cast<VIDEO_STREAM_CONFIG_CAPS*>(caps);
    c = VIDEO_STREAM_CONFIG_CAPS{};
    c.guid = FORMAT_VideoInfo;
    c.InputSize = c.MinCroppingSize = c.MaxCroppingSize = c.MinOutputSize = c.MaxOutputSize = size;
    c.CropGranularityX = c.CropGranularityY = c.CropAlignX = c.CropAlignY = 1;
    c.OutputGranularityX = c.OutputGranularityY = 1;
    c.MinFrameInterval = SECOND / 60;
    c.MaxFrameInterval = SECOND / 5;
    const uint64_t bits = uint64_t(t->lSampleSize) * 8;
    c.MinBitsPerSecond = LONG(std::min<uint64_t>(MAXLONG, bits * 5));
    c.MaxBitsPerSecond = LONG(std::min<uint64_t>(MAXLONG, bits * 60));
    *out = t;
    return S_OK;
}

HRESULT Pin::begin() {
    // An app may run a graph in which it does not use us.
    if (!peer_ || !pool_) return S_OK;
    const HRESULT hr = pool_->Commit();
    if (FAILED(hr)) return hr;
    frames_.start();
    on_ = true;
    thread_ = CreateThread(nullptr, 0, run, this, 0, nullptr);
    return thread_ ? S_OK : E_FAIL;
}

void Pin::halt() {
    on_ = false;
    // Lets go of a thread that waits for a buffer.
    if (pool_) pool_->Decommit();
    if (thread_) {
        WaitForSingleObject(thread_, INFINITE);
        CloseHandle(thread_);
        thread_ = nullptr;
    }
    frames_.stop();
}

DWORD WINAPI Pin::run(void* me) {
    const HRESULT began = CoInitializeEx(nullptr, COINIT_MULTITHREADED);
    static_cast<Pin*>(me)->send();
    if (SUCCEEDED(began)) CoUninitialize();
    return 0;
}

void Pin::send() {
    const REFERENCE_TIME each = each_of(type_);
    ULONGLONG next = GetTickCount64() * 10'000;
    bool first = true;
    while (on_) {
        if (f_->state != State_Running) {
            Sleep(5);
            next = GetTickCount64() * 10'000;
            continue;
        }
        const ULONGLONG at = GetTickCount64() * 10'000;
        if (at < next) {
            Sleep(DWORD(std::min<ULONGLONG>(50, (next - at) / 10'000 + 1)));
            continue;
        }
        // After a pause of the computer it goes on from here, without hurry.
        next = at > next + SECOND ? at + each : next + each;
        ComPtr<IMediaSample> s;
        if (FAILED(pool_->GetBuffer(&s, nullptr, nullptr, 0))) break;
        BYTE* to = nullptr;
        if (FAILED(s->GetPointer(&to)) || s->GetSize() < long(video(type_)->bmiHeader.biSizeImage)) break;
        paint(to);
        s->SetActualDataLength(long(video(type_)->bmiHeader.biSizeImage));
        s->SetSyncPoint(TRUE);
        s->SetDiscontinuity(first);
        first = false;
        REFERENCE_TIME a = 0;
        if (f_->now(a)) {
            REFERENCE_TIME b = a + each;
            s->SetTime(&a, &b);
        }
        if (in_->Receive(s.Get()) != S_OK) break;
    }
}

void Pin::paint(BYTE* to) {
    const auto& b = video(type_)->bmiHeader;
    const uint32_t w = uint32_t(b.biWidth), h = uint32_t(std::abs(b.biHeight));
    const size_t luma = size_t(w) * h;
    if (type_.subtype == MEDIASUBTYPE_NV12) {
        frames_.draw(to, to + luma, w, w, h);
        return;
    }
    nv12_.resize(luma * 3 / 2);
    frames_.draw(nv12_.data(), nv12_.data() + luma, w, w, h);
    const uint8_t* uv = nv12_.data() + luma;
    if (type_.subtype == KIND_I420) {
        std::memcpy(to, nv12_.data(), luma);
        for (size_t i = 0; i < luma / 4; ++i) {
            to[luma + i] = uv[2 * i];
            to[luma + luma / 4 + i] = uv[2 * i + 1];
        }
        return;
    }
    for (uint32_t y = 0; y < h; ++y) {
        const uint8_t *l = nv12_.data() + size_t(y) * w, *c = uv + size_t(y / 2) * w;
        for (uint32_t x = 0; x < w; x += 2, to += 4) {
            to[0] = l[x];
            to[1] = c[x];
            to[2] = l[x + 1];
            to[3] = c[x + 1];
        }
    }
}

}  // namespace

HRESULT make_filter(REFIID iid, void** out) {
    auto* f = new (std::nothrow) Filter();
    if (!f) return E_OUTOFMEMORY;
    const HRESULT hr = f->QueryInterface(iid, out);
    f->Release();
    return hr;
}
