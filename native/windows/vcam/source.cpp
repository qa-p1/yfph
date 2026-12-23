// SPDX-License-Identifier: MIT
// The camera for Windows 11: a media source that Windows' camera service loads and gives to every
// app. yfph asks for it with MFCreateVirtualCamera.
#include "frames.h"

#include <dshow.h>
#include <ks.h>
#include <ksmedia.h>
#include <ksproxy.h>
#include <mfapi.h>
#include <mferror.h>
#include <mfidl.h>
#include <deque>
#include <new>

#ifdef __MINGW32__
#include "old_headers.h"
#else
#include <mfsensorgroup.h>  // Camera profiles.
#endif

namespace {

constexpr LONGLONG SECOND = 10'000'000;
const HRESULT NO_SUCH = HRESULT_FROM_WIN32(ERROR_SET_NOT_FOUND);
struct Rate {
    UINT32 n;
};
constexpr Rate RATES[] = {{30}, {60}};

HRESULT make_type(Size s, UINT32 rate, IMFMediaType** out) {
    ComPtr<IMFMediaType> t;
    HRESULT hr = MFCreateMediaType(&t);
    if (FAILED(hr)) return hr;
    t->SetGUID(MF_MT_MAJOR_TYPE, MFMediaType_Video);
    t->SetGUID(MF_MT_SUBTYPE, MFVideoFormat_NV12);
    t->SetUINT32(MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive);
    t->SetUINT32(MF_MT_ALL_SAMPLES_INDEPENDENT, TRUE);
    t->SetUINT32(MF_MT_FIXED_SIZE_SAMPLES, TRUE);
    t->SetUINT32(MF_MT_DEFAULT_STRIDE, s.w);
    t->SetUINT32(MF_MT_SAMPLE_SIZE, s.w * s.h * 3 / 2);
    t->SetUINT32(MF_MT_AVG_BITRATE, s.w * s.h * 12 * rate);
    t->SetUINT32(MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235);
    MFSetAttributeSize(t.Get(), MF_MT_FRAME_SIZE, s.w, s.h);
    MFSetAttributeRatio(t.Get(), MF_MT_FRAME_RATE, rate, 1);
    MFSetAttributeRatio(t.Get(), MF_MT_PIXEL_ASPECT_RATIO, 1, 1);
    *out = t.Detach();
    return S_OK;
}

// What the camera service wants to know about the stream.
HRESULT describe(IMFAttributes* a) {
    HRESULT hr = a->SetGUID(MF_DEVICESTREAM_STREAM_CATEGORY, PINNAME_VIDEO_CAPTURE);
    if (SUCCEEDED(hr)) hr = a->SetUINT32(MF_DEVICESTREAM_STREAM_ID, 0);
    // Several apps may look at the same time.
    if (SUCCEEDED(hr)) hr = a->SetUINT32(MF_DEVICESTREAM_FRAMESERVER_SHARED, 1);
    if (SUCCEEDED(hr)) {
        hr = a->SetUINT32(MF_DEVICESTREAM_ATTRIBUTE_FRAMESOURCE_TYPES, UINT32(MFFrameSourceTypes_Color));
    }
    return hr;
}

// The three questions of drivers, to all of which the answer is "I have no such thing".
#define NO_KS                                                                               \
    STDMETHODIMP KsProperty(PKSPROPERTY, ULONG, LPVOID, ULONG, ULONG* n) override {         \
        if (n) *n = 0;                                                                      \
        return NO_SUCH;                                                                     \
    }                                                                                       \
    STDMETHODIMP KsMethod(PKSMETHOD, ULONG, LPVOID, ULONG, ULONG* n) override {             \
        if (n) *n = 0;                                                                      \
        return NO_SUCH;                                                                     \
    }                                                                                       \
    STDMETHODIMP KsEvent(PKSEVENT, ULONG, LPVOID, ULONG, ULONG* n) override {               \
        if (n) *n = 0;                                                                      \
        return NO_SUCH;                                                                     \
    }

// Events go through a queue of the system.
#define EVENTS                                                                              \
    STDMETHODIMP GetEvent(DWORD flags, IMFMediaEvent** out) override {                      \
        auto q = queue();                                                                   \
        return q ? q->GetEvent(flags, out) : MF_E_SHUTDOWN;                                 \
    }                                                                                       \
    STDMETHODIMP BeginGetEvent(IMFAsyncCallback* cb, IUnknown* state) override {            \
        auto q = queue();                                                                   \
        return q ? q->BeginGetEvent(cb, state) : MF_E_SHUTDOWN;                             \
    }                                                                                       \
    STDMETHODIMP EndGetEvent(IMFAsyncResult* r, IMFMediaEvent** out) override {             \
        auto q = queue();                                                                   \
        return q ? q->EndGetEvent(r, out) : MF_E_SHUTDOWN;                                  \
    }                                                                                       \
    STDMETHODIMP QueueEvent(MediaEventType what, REFGUID ext, HRESULT hr, const PROPVARIANT* v) override { \
        auto q = queue();                                                                   \
        return q ? q->QueueEventParamVar(what, ext, hr, v) : MF_E_SHUTDOWN;                 \
    }                                                                                       \
    ComPtr<IMFMediaEventQueue> queue() {                                                    \
        Lock l(lock_);                                                                      \
        return queue_;                                                                      \
    }

class Stream final : public Counted, public IMFMediaStream2, public IKsControl {
public:
    ~Stream() { rest(); }
    COUNTED
    EVENTS
    NO_KS

    HRESULT set_up(IMFMediaSource* source) {
        source_ = source;
        HRESULT hr = MFCreateEventQueue(&queue_);
        if (SUCCEEDED(hr)) hr = MFCreateAttributes(&about_, 4);
        if (SUCCEEDED(hr)) hr = describe(about_.Get());
        std::vector<ComPtr<IMFMediaType>> types;
        std::vector<IMFMediaType*> plain;
        for (const Rate r : RATES) {
            for (const Size s : SIZES) {
                ComPtr<IMFMediaType> t;
                if (SUCCEEDED(hr)) hr = make_type(s, r.n, &t);
                plain.push_back(t.Get());
                types.push_back(std::move(t));
            }
        }
        if (SUCCEEDED(hr)) hr = MFCreateStreamDescriptor(0, DWORD(plain.size()), plain.data(), &descriptor_);
        if (SUCCEEDED(hr)) hr = describe(descriptor_.Get());
        ComPtr<IMFMediaTypeHandler> types_of;
        if (SUCCEEDED(hr)) hr = descriptor_->GetMediaTypeHandler(&types_of);
        if (SUCCEEDED(hr)) hr = types_of->SetCurrentMediaType(plain[0]);
        return hr;
    }

    STDMETHODIMP QueryInterface(REFIID iid, void** out) override {
        if (!out) return E_POINTER;
        *out = nullptr;
        if (iid == IID_IUnknown || iid == __uuidof(IMFMediaEventGenerator) || iid == __uuidof(IMFMediaStream) ||
            iid == __uuidof(IMFMediaStream2)) {
            *out = static_cast<IMFMediaStream2*>(this);
        } else if (iid == __uuidof(IKsControl)) {
            *out = static_cast<IKsControl*>(this);
        } else {
            return E_NOINTERFACE;
        }
        AddRef();
        return S_OK;
    }

    STDMETHODIMP GetMediaSource(IMFMediaSource** out) override {
        if (!out) return E_POINTER;
        *out = nullptr;
        Lock l(lock_);
        return source_ ? source_.CopyTo(out) : MF_E_SHUTDOWN;
    }
    STDMETHODIMP GetStreamDescriptor(IMFStreamDescriptor** out) override {
        if (!out) return E_POINTER;
        *out = nullptr;
        Lock l(lock_);
        return descriptor_ ? descriptor_.CopyTo(out) : MF_E_SHUTDOWN;
    }
    STDMETHODIMP RequestSample(IUnknown* token) override {
        Lock l(lock_);
        if (!queue_) return MF_E_SHUTDOWN;
        if (state_ != MF_STREAM_STATE_RUNNING) return MF_E_MEDIA_SOURCE_WRONGSTATE;
        asked_.emplace_back(token);
        SetEvent(work_);
        return S_OK;
    }

    STDMETHODIMP SetStreamState(MF_STREAM_STATE next) override {
        MF_STREAM_STATE was;
        GetStreamState(&was);
        if (was == next) return S_OK;
        if (next == MF_STREAM_STATE_RUNNING) return go(nullptr);
        if (next == MF_STREAM_STATE_STOPPED) return halt();
        if (next != MF_STREAM_STATE_PAUSED || was != MF_STREAM_STATE_RUNNING) return MF_E_INVALID_STATE_TRANSITION;
        Lock l(lock_);
        state_ = next;
        return S_OK;
    }
    STDMETHODIMP GetStreamState(MF_STREAM_STATE* out) override {
        if (!out) return E_POINTER;
        Lock l(lock_);
        *out = state_;
        return S_OK;
    }

    HRESULT go(IMFMediaType* type) {
        rest();
        ComPtr<IMFMediaEventQueue> q;
        {
            Lock l(lock_);
            if (!queue_) return MF_E_SHUTDOWN;
            q = queue_;
            if (type) type_ = type;
            if (!type_) return MF_E_INVALIDREQUEST;
            UINT32 w = 0, h = 0, n = 30, d = 1;
            HRESULT hr = MFGetAttributeSize(type_.Get(), MF_MT_FRAME_SIZE, &w, &h);
            if (FAILED(hr)) return hr;
            MFGetAttributeRatio(type_.Get(), MF_MT_FRAME_RATE, &n, &d);
            size_ = {w, h};
            each_ = n && d ? SECOND * d / n : SECOND / 30;
            if (pool_) {
                pool_->UninitializeSampleAllocator();
                hr = pool_->InitializeSampleAllocator(10, type_.Get());
                if (FAILED(hr)) return hr;
            }
            asked_.clear();
            state_ = MF_STREAM_STATE_RUNNING;
        }
        frames_.start();
        on_ = true;
        thread_ = CreateThread(nullptr, 0, run, this, 0, nullptr);
        if (!thread_) return E_FAIL;
        return q->QueueEventParamVar(MEStreamStarted, GUID_NULL, S_OK, nullptr);
    }

    HRESULT halt() {
        rest();
        Lock l(lock_);
        if (!queue_) return MF_E_SHUTDOWN;
        if (state_ == MF_STREAM_STATE_STOPPED) return S_OK;
        state_ = MF_STREAM_STATE_STOPPED;
        asked_.clear();
        if (pool_) pool_->UninitializeSampleAllocator();
        return queue_->QueueEventParamVar(MEStreamStopped, GUID_NULL, S_OK, nullptr);
    }

    void end() {
        rest();
        Lock l(lock_);
        state_ = MF_STREAM_STATE_STOPPED;
        asked_.clear();
        if (queue_) queue_->Shutdown();
        queue_.Reset();
        pool_.Reset();
        descriptor_.Reset();
        source_.Reset();
    }

    HRESULT pool(IUnknown* p) {
        ComPtr<IMFVideoSampleAllocator> next;
        const HRESULT hr = p->QueryInterface(IID_PPV_ARGS(&next));
        Lock l(lock_);
        if (SUCCEEDED(hr)) pool_ = next;
        return hr;
    }
    HRESULT about(IMFAttributes** out) { return about_.CopyTo(out); }

private:
    static DWORD WINAPI run(void* me) {
        const HRESULT began = CoInitializeEx(nullptr, COINIT_MULTITHREADED);
        static_cast<Stream*>(me)->send();
        if (SUCCEEDED(began)) CoUninitialize();
        return 0;
    }

    // Ends the thread. Never call it with the lock held: the thread takes it too.
    void rest() {
        on_ = false;
        SetEvent(work_);
        if (thread_) {
            WaitForSingleObject(thread_, INFINITE);
            CloseHandle(thread_);
            thread_ = nullptr;
        }
        frames_.stop();
    }

    // Answers each question for a picture at the pace of the chosen type, and not faster.
    void send() {
        LONGLONG next = MFGetSystemTime();
        while (on_) {
            bool any;
            {
                Lock l(lock_);
                any = !asked_.empty();
            }
            if (!any) {
                WaitForSingleObject(work_, 100);
                continue;
            }
            const LONGLONG now = MFGetSystemTime();
            if (now < next) {
                Sleep(DWORD((next - now) / 10'000 + 1));
                continue;
            }
            next = now > next + each_ * 4 ? now + each_ : next + each_;
            ComPtr<IUnknown> token;
            {
                Lock l(lock_);
                if (asked_.empty()) continue;
                token = asked_.front();
                asked_.pop_front();
            }
            give(token.Get());
        }
    }

    void give(IUnknown* token) {
        ComPtr<IMFMediaEventQueue> q;
        ComPtr<IMFVideoSampleAllocator> pool;
        {
            Lock l(lock_);
            q = queue_;
            pool = pool_;
        }
        if (!q) return;
        ComPtr<IMFSample> s;
        const HRESULT hr = make(pool.Get(), &s);
        if (FAILED(hr)) {
            // The app would wait forever if it did not hear about this.
            q->QueueEventParamVar(MEError, GUID_NULL, hr, nullptr);
            return;
        }
        s->SetSampleTime(MFGetSystemTime());
        s->SetSampleDuration(each_);
        if (token) s->SetUnknown(MFSampleExtension_Token, token);
        q->QueueEventParamUnk(MEMediaSample, GUID_NULL, S_OK, s.Get());
    }

    HRESULT make(IMFVideoSampleAllocator* pool, IMFSample** out) {
        ComPtr<IMFSample> s;
        ComPtr<IMFMediaBuffer> b;
        const DWORD bytes = size_.w * size_.h * 3 / 2;
        HRESULT hr;
        if (pool) {
            hr = pool->AllocateSample(&s);
            // All of them are still in use by the app: wait a moment for one.
            for (int i = 0; i < 50 && hr == MF_E_SAMPLEALLOCATOR_EMPTY && on_; ++i) {
                Sleep(2);
                hr = pool->AllocateSample(&s);
            }
            if (SUCCEEDED(hr)) hr = s->GetBufferByIndex(0, &b);
        } else {
            hr = MFCreateSample(&s);
            if (SUCCEEDED(hr)) hr = MFCreateMemoryBuffer(bytes, &b);
            if (SUCCEEDED(hr)) hr = s->AddBuffer(b.Get());
        }
        if (FAILED(hr)) return hr;
        BYTE* at = nullptr;
        ComPtr<IMF2DBuffer2> flat;
        if (SUCCEEDED(b.As(&flat))) {
            BYTE* start = nullptr;
            LONG pitch = 0;
            DWORD size = 0;
            hr = flat->Lock2DSize(MF2DBuffer_LockFlags_Write, &at, &pitch, &start, &size);
            if (FAILED(hr)) return hr;
            if (pitch >= LONG(size_.w)) frames_.draw(at, at + size_t(pitch) * size_.h, size_t(pitch), size_.w, size_.h);
            flat->Unlock2D();
        } else {
            DWORD room = 0;
            hr = b->Lock(&at, &room, nullptr);
            if (FAILED(hr)) return hr;
            if (room >= bytes) frames_.draw(at, at + size_t(size_.w) * size_.h, size_.w, size_.w, size_.h);
            b->Unlock();
        }
        b->SetCurrentLength(bytes);
        *out = s.Detach();
        return S_OK;
    }

    SRWLOCK lock_ = SRWLOCK_INIT;
    ComPtr<IMFMediaEventQueue> queue_;
    ComPtr<IMFMediaSource> source_;
    ComPtr<IMFAttributes> about_;
    ComPtr<IMFStreamDescriptor> descriptor_;
    ComPtr<IMFMediaType> type_;
    ComPtr<IMFVideoSampleAllocator> pool_;
    std::deque<ComPtr<IUnknown>> asked_;
    MF_STREAM_STATE state_ = MF_STREAM_STATE_STOPPED;
    Size size_{1280, 720};
    LONGLONG each_ = SECOND / 30;
    Frames frames_;
    HANDLE work_ = CreateEventW(nullptr, FALSE, FALSE, nullptr);
    HANDLE thread_ = nullptr;
    std::atomic<bool> on_{false};
};

class Source final : public Counted,
                     public IMFMediaSource2,
                     public IMFGetService,
                     public IKsControl,
                     public IMFSampleAllocatorControl {
public:
    ~Source() { Shutdown(); }
    COUNTED
    EVENTS
    NO_KS

    HRESULT set_up(IMFAttributes* given) {
        HRESULT hr = MFCreateEventQueue(&queue_);
        if (SUCCEEDED(hr)) hr = MFCreateAttributes(&about_, 4);
        if (SUCCEEDED(hr) && given) hr = given->CopyAllItems(about_.Get());
        if (SUCCEEDED(hr)) hr = profiles();
        if (SUCCEEDED(hr)) {
            stream_ = own(new (std::nothrow) Stream());
            hr = stream_ ? stream_->set_up(this) : E_OUTOFMEMORY;
        }
        ComPtr<IMFStreamDescriptor> d;
        if (SUCCEEDED(hr)) hr = stream_->GetStreamDescriptor(&d);
        if (SUCCEEDED(hr)) hr = MFCreatePresentationDescriptor(1, d.GetAddressOf(), &descriptor_);
        return hr;
    }

    STDMETHODIMP QueryInterface(REFIID iid, void** out) override {
        if (!out) return E_POINTER;
        *out = nullptr;
        if (iid == IID_IUnknown || iid == __uuidof(IMFMediaEventGenerator) || iid == __uuidof(IMFMediaSource) ||
            iid == __uuidof(IMFMediaSourceEx) || iid == __uuidof(IMFMediaSource2)) {
            *out = static_cast<IMFMediaSource2*>(this);
        } else if (iid == __uuidof(IMFGetService)) {
            *out = static_cast<IMFGetService*>(this);
        } else if (iid == __uuidof(IKsControl)) {
            *out = static_cast<IKsControl*>(this);
        } else if (iid == __uuidof(IMFSampleAllocatorControl)) {
            *out = static_cast<IMFSampleAllocatorControl*>(this);
        } else {
            return E_NOINTERFACE;
        }
        AddRef();
        return S_OK;
    }

    STDMETHODIMP GetCharacteristics(DWORD* out) override {
        if (!out) return E_POINTER;
        *out = MFMEDIASOURCE_IS_LIVE;
        return queue() ? S_OK : MF_E_SHUTDOWN;
    }
    STDMETHODIMP CreatePresentationDescriptor(IMFPresentationDescriptor** out) override {
        if (!out) return E_POINTER;
        *out = nullptr;
        Lock l(lock_);
        return descriptor_ ? descriptor_->Clone(out) : MF_E_SHUTDOWN;
    }
    STDMETHODIMP Start(IMFPresentationDescriptor* p, const GUID* format, const PROPVARIANT* at) override {
        if (!p || !at) return E_INVALIDARG;
        if (format && *format != GUID_NULL) return MF_E_UNSUPPORTED_TIME_FORMAT;
        ComPtr<Stream> s;
        ComPtr<IMFMediaEventQueue> q;
        bool before;
        {
            Lock l(lock_);
            if (!queue_) return MF_E_SHUTDOWN;
            s = stream_;
            q = queue_;
            before = seen_;
        }
        BOOL wanted = FALSE;
        ComPtr<IMFStreamDescriptor> d;
        HRESULT hr = p->GetStreamDescriptorByIndex(0, &wanted, &d);
        if (FAILED(hr)) return hr;
        if (wanted) {
            ComPtr<IMFMediaTypeHandler> types;
            ComPtr<IMFMediaType> type;
            hr = d->GetMediaTypeHandler(&types);
            if (SUCCEEDED(hr)) hr = types->GetCurrentMediaType(&type);
            if (SUCCEEDED(hr)) {
                hr = q->QueueEventParamUnk(before ? MEUpdatedStream : MENewStream, GUID_NULL, S_OK,
                                           static_cast<IMFMediaStream*>(s.Get()));
            }
            if (SUCCEEDED(hr)) hr = s->go(type.Get());
        } else {
            hr = s->halt();
        }
        if (FAILED(hr)) return hr;
        {
            Lock l(lock_);
            seen_ = seen_ || wanted;
        }
        PROPVARIANT now;
        PropVariantInit(&now);
        now.vt = VT_I8;
        now.hVal.QuadPart = MFGetSystemTime();
        return q->QueueEventParamVar(MESourceStarted, GUID_NULL, S_OK, &now);
    }
    STDMETHODIMP Stop() override {
        ComPtr<Stream> s;
        ComPtr<IMFMediaEventQueue> q;
        {
            Lock l(lock_);
            if (!queue_) return MF_E_SHUTDOWN;
            s = stream_;
            q = queue_;
        }
        const HRESULT hr = s->halt();
        if (FAILED(hr)) return hr;
        PROPVARIANT now;
        PropVariantInit(&now);
        now.vt = VT_I8;
        now.hVal.QuadPart = MFGetSystemTime();
        return q->QueueEventParamVar(MESourceStopped, GUID_NULL, S_OK, &now);
    }
    STDMETHODIMP Pause() override { return MF_E_INVALID_STATE_TRANSITION; }
    STDMETHODIMP Shutdown() override {
        ComPtr<Stream> s;
        {
            Lock l(lock_);
            if (!queue_) return MF_E_SHUTDOWN;
            queue_->Shutdown();
            queue_.Reset();
            descriptor_.Reset();
            s.Swap(stream_);
        }
        if (s) s->end();
        return S_OK;
    }

    STDMETHODIMP GetSourceAttributes(IMFAttributes** out) override {
        if (!out) return E_POINTER;
        return about_.CopyTo(out);
    }
    STDMETHODIMP GetStreamAttributes(DWORD id, IMFAttributes** out) override {
        if (!out) return E_POINTER;
        *out = nullptr;
        Lock l(lock_);
        if (!stream_) return MF_E_SHUTDOWN;
        return id == 0 ? stream_->about(out) : MF_E_INVALIDSTREAMNUMBER;
    }
    // Pictures are made by the processor, so the graphics card is not needed.
    STDMETHODIMP SetD3DManager(IUnknown*) override { return E_NOTIMPL; }
    STDMETHODIMP SetMediaType(DWORD id, IMFMediaType* t) override {
        if (!t) return E_POINTER;
        return id == 0 ? S_OK : MF_E_INVALIDSTREAMNUMBER;
    }

    STDMETHODIMP GetService(REFGUID, REFIID, LPVOID* out) override {
        if (!out) return E_POINTER;
        *out = nullptr;
        return MF_E_UNSUPPORTED_SERVICE;
    }

    STDMETHODIMP SetDefaultAllocator(DWORD id, IUnknown* pool) override {
        if (!pool) return E_POINTER;
        if (id != 0) return MF_E_INVALIDSTREAMNUMBER;
        ComPtr<Stream> s;
        {
            Lock l(lock_);
            s = stream_;
        }
        return s ? s->pool(pool) : MF_E_SHUTDOWN;
    }
    STDMETHODIMP GetAllocatorUsage(DWORD id, DWORD* in, MFSampleAllocatorUsage* out) override {
        if (!in || !out) return E_POINTER;
        if (id != 0) return MF_E_INVALIDSTREAMNUMBER;
        *in = id;
        *out = MFSampleAllocatorUsage_UsesProvidedAllocator;
        return S_OK;
    }

private:
    HRESULT profiles() {
#ifdef __MINGW32__
        return S_OK;
#else
        ComPtr<IMFSensorProfileCollection> all;
        ComPtr<IMFSensorProfile> one;
        HRESULT hr = MFCreateSensorProfileCollection(&all);
        if (SUCCEEDED(hr)) hr = MFCreateSensorProfile(KSCAMERAPROFILE_Legacy, 0, nullptr, &one);
        if (SUCCEEDED(hr)) hr = one->AddProfileFilter(0, L"((RES==;FRT<=30,1;SUT==))");
        if (SUCCEEDED(hr)) hr = all->AddProfile(one.Get());
        if (SUCCEEDED(hr)) {
            hr = MFCreateSensorProfile(KSCAMERAPROFILE_HighFrameRate, 0, nullptr, one.ReleaseAndGetAddressOf());
        }
        if (SUCCEEDED(hr)) hr = one->AddProfileFilter(0, L"((RES==;FRT>=60,1;SUT==))");
        if (SUCCEEDED(hr)) hr = all->AddProfile(one.Get());
        if (SUCCEEDED(hr)) hr = about_->SetUnknown(MF_DEVICEMFT_SENSORPROFILE_COLLECTION, all.Get());
        return hr;
#endif
    }

    SRWLOCK lock_ = SRWLOCK_INIT;
    ComPtr<IMFMediaEventQueue> queue_;
    ComPtr<IMFAttributes> about_;
    ComPtr<IMFPresentationDescriptor> descriptor_;
    ComPtr<Stream> stream_;
    bool seen_ = false;
};

// What Windows makes first: it carries settings, and makes the source when it is needed.
class Activate final : public Counted, public IMFActivate {
public:
    HRESULT set_up() { return MFCreateAttributes(&a_, 4); }
    COUNTED

    STDMETHODIMP QueryInterface(REFIID iid, void** out) override {
        if (!out) return E_POINTER;
        *out = nullptr;
        if (iid != IID_IUnknown && iid != __uuidof(IMFAttributes) && iid != __uuidof(IMFActivate)) {
            return E_NOINTERFACE;
        }
        *out = static_cast<IMFActivate*>(this);
        AddRef();
        return S_OK;
    }
    STDMETHODIMP ActivateObject(REFIID iid, void** out) override {
        if (!out) return E_POINTER;
        *out = nullptr;
        ComPtr<Source> s;
        s = own(new (std::nothrow) Source());
        if (!s) return E_OUTOFMEMORY;
        HRESULT hr = s->set_up(a_.Get());
        if (SUCCEEDED(hr)) hr = s->QueryInterface(iid, out);
        if (SUCCEEDED(hr)) made_ = s;
        else s->Shutdown();
        return hr;
    }
    STDMETHODIMP ShutdownObject() override {
        if (made_) made_->Shutdown();
        made_.Reset();
        return S_OK;
    }
    STDMETHODIMP DetachObject() override {
        made_.Reset();
        return S_OK;
    }

    STDMETHODIMP GetItem(REFGUID k, PROPVARIANT* v) override { return a_->GetItem(k, v); }
    STDMETHODIMP GetItemType(REFGUID k, MF_ATTRIBUTE_TYPE* v) override { return a_->GetItemType(k, v); }
    STDMETHODIMP CompareItem(REFGUID k, REFPROPVARIANT v, BOOL* r) override { return a_->CompareItem(k, v, r); }
    STDMETHODIMP Compare(IMFAttributes* o, MF_ATTRIBUTES_MATCH_TYPE m, BOOL* r) override { return a_->Compare(o, m, r); }
    STDMETHODIMP GetUINT32(REFGUID k, UINT32* v) override { return a_->GetUINT32(k, v); }
    STDMETHODIMP GetUINT64(REFGUID k, UINT64* v) override { return a_->GetUINT64(k, v); }
    STDMETHODIMP GetDouble(REFGUID k, double* v) override { return a_->GetDouble(k, v); }
    STDMETHODIMP GetGUID(REFGUID k, GUID* v) override { return a_->GetGUID(k, v); }
    STDMETHODIMP GetStringLength(REFGUID k, UINT32* n) override { return a_->GetStringLength(k, n); }
    STDMETHODIMP GetString(REFGUID k, LPWSTR v, UINT32 n, UINT32* got) override { return a_->GetString(k, v, n, got); }
    STDMETHODIMP GetAllocatedString(REFGUID k, LPWSTR* v, UINT32* n) override { return a_->GetAllocatedString(k, v, n); }
    STDMETHODIMP GetBlobSize(REFGUID k, UINT32* n) override { return a_->GetBlobSize(k, n); }
    STDMETHODIMP GetBlob(REFGUID k, UINT8* v, UINT32 n, UINT32* got) override { return a_->GetBlob(k, v, n, got); }
    STDMETHODIMP GetAllocatedBlob(REFGUID k, UINT8** v, UINT32* n) override { return a_->GetAllocatedBlob(k, v, n); }
    STDMETHODIMP GetUnknown(REFGUID k, REFIID iid, LPVOID* v) override { return a_->GetUnknown(k, iid, v); }
    STDMETHODIMP SetItem(REFGUID k, REFPROPVARIANT v) override { return a_->SetItem(k, v); }
    STDMETHODIMP DeleteItem(REFGUID k) override { return a_->DeleteItem(k); }
    STDMETHODIMP DeleteAllItems() override { return a_->DeleteAllItems(); }
    STDMETHODIMP SetUINT32(REFGUID k, UINT32 v) override { return a_->SetUINT32(k, v); }
    STDMETHODIMP SetUINT64(REFGUID k, UINT64 v) override { return a_->SetUINT64(k, v); }
    STDMETHODIMP SetDouble(REFGUID k, double v) override { return a_->SetDouble(k, v); }
    STDMETHODIMP SetGUID(REFGUID k, REFGUID v) override { return a_->SetGUID(k, v); }
    STDMETHODIMP SetString(REFGUID k, LPCWSTR v) override { return a_->SetString(k, v); }
    STDMETHODIMP SetBlob(REFGUID k, const UINT8* v, UINT32 n) override { return a_->SetBlob(k, v, n); }
    STDMETHODIMP SetUnknown(REFGUID k, IUnknown* v) override { return a_->SetUnknown(k, v); }
    STDMETHODIMP LockStore() override { return a_->LockStore(); }
    STDMETHODIMP UnlockStore() override { return a_->UnlockStore(); }
    STDMETHODIMP GetCount(UINT32* n) override { return a_->GetCount(n); }
    STDMETHODIMP GetItemByIndex(UINT32 i, GUID* k, PROPVARIANT* v) override { return a_->GetItemByIndex(i, k, v); }
    STDMETHODIMP CopyAllItems(IMFAttributes* to) override { return a_->CopyAllItems(to); }

private:
    ComPtr<IMFAttributes> a_;
    ComPtr<Source> made_;
};

}  // namespace

HRESULT make_source(REFIID iid, void** out) {
    ComPtr<Activate> a;
    a = own(new (std::nothrow) Activate());
    if (!a) return E_OUTOFMEMORY;
    const HRESULT hr = a->set_up();
    return SUCCEEDED(hr) ? a->QueryInterface(iid, out) : hr;
}
