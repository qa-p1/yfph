// SPDX-License-Identifier: MIT
// yfph macOS CoreAudio HAL AudioServerPlugIn (`yfph.driver`).
//
// Written from scratch against Apple's public CoreAudio AudioServerPlugIn API
// (following Apple's NullAudio sample architecture; contains zero GPL code).
// Exposes one output stream (yfph-engine writes 48 kHz Float32 mono audio here)
// coupled through a lock-free ring buffer to one input stream named "yfph Mic".

#include <CoreAudio/AudioServerPlugIn.h>
#include <CoreFoundation/CoreFoundation.h>
#include <mach/mach_time.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdint.h>
#include <string.h>

enum {
    kObjectID_PlugIn = kAudioObjectPlugInObject,
    kObjectID_Device = 2,
    kObjectID_Stream_Input = 3,
    kObjectID_Stream_Output = 4,
};

#define YFPH_SAMPLE_RATE 48000.0
#define YFPH_RING_FRAMES 16384u  // ~341 ms power-of-2 ring buffer
#define YFPH_RING_MASK (YFPH_RING_FRAMES - 1u)

static float g_ring[YFPH_RING_FRAMES];
static _Atomic uint32_t g_write_idx = 0;
static _Atomic uint32_t g_read_idx = 0;
static _Atomic uint32_t g_io_clients = 0;
static _Atomic uint32_t g_ref_count = 1;
static Float64 g_host_ticks_per_frame = 0.0;
static uint64_t g_anchor_host_time = 0;
static pthread_mutex_t g_state_lock = PTHREAD_MUTEX_INITIALIZER;

static AudioServerPlugInHostRef g_host = NULL;

static void yfph_init_clock(void) {
    mach_timebase_info_data_t tb;
    mach_timebase_info(&tb);
    double nanos_per_tick = (double)tb.numer / (double)tb.denom;
    double ticks_per_sec = 1e9 / nanos_per_tick;
    g_host_ticks_per_frame = ticks_per_sec / YFPH_SAMPLE_RATE;
}

static HRESULT YfphQueryInterface(void* inDriver, REFIID inUUID, LPVOID* outInterface);
static ULONG YfphAddRef(void* inDriver);
static ULONG YfphRelease(void* inDriver);
static OSStatus YfphInitialize(AudioServerPlugInDriverRef inDriver, AudioServerPlugInHostRef inHost);
static OSStatus YfphCreateDevice(AudioServerPlugInDriverRef inDriver, CFDictionaryRef inDesc,
                                 const AudioServerPlugInClientInfo* inClient, AudioObjectID* outId);
static OSStatus YfphDestroyDevice(AudioServerPlugInDriverRef inDriver, AudioObjectID inId);
static OSStatus YfphAddDeviceClient(AudioServerPlugInDriverRef inDriver, AudioObjectID inId,
                                    const AudioServerPlugInClientInfo* inClient);
static OSStatus YfphRemoveDeviceClient(AudioServerPlugInDriverRef inDriver, AudioObjectID inId,
                                       const AudioServerPlugInClientInfo* inClient);
static OSStatus YfphPerformDeviceConfigurationChange(AudioServerPlugInDriverRef inDriver,
                                                     AudioObjectID inId, UInt64 inAction, void* inInfo);
static OSStatus YfphAbortDeviceConfigurationChange(AudioServerPlugInDriverRef inDriver,
                                                   AudioObjectID inId, UInt64 inAction, void* inInfo);
static Boolean YfphHasProperty(AudioServerPlugInDriverRef inDriver, AudioObjectID inObjectID,
                               pid_t inClientPid, const AudioObjectPropertyAddress* inAddress);
static OSStatus YfphIsPropertySettable(AudioServerPlugInDriverRef inDriver, AudioObjectID inObjectID,
                                      pid_t inClientPid, const AudioObjectPropertyAddress* inAddress,
                                      Boolean* outIsSettable);
static OSStatus YfphGetPropertyDataSize(AudioServerPlugInDriverRef inDriver, AudioObjectID inObjectID,
                                        pid_t inClientPid, const AudioObjectPropertyAddress* inAddress,
                                        UInt32 inQualifierSize, const void* inQualifier, UInt32* outSize);
static OSStatus YfphGetPropertyData(AudioServerPlugInDriverRef inDriver, AudioObjectID inObjectID,
                                    pid_t inClientPid, const AudioObjectPropertyAddress* inAddress,
                                    UInt32 inQualifierSize, const void* inQualifier, UInt32 inDataSize,
                                    UInt32* outDataSize, void* outData);
static OSStatus YfphSetPropertyData(AudioServerPlugInDriverRef inDriver, AudioObjectID inObjectID,
                                    pid_t inClientPid, const AudioObjectPropertyAddress* inAddress,
                                    UInt32 inQualifierSize, const void* inQualifier, UInt32 inDataSize,
                                    const void* inData);
static OSStatus YfphStartIO(AudioServerPlugInDriverRef inDriver, AudioObjectID inId, UInt32 inClientID);
static OSStatus YfphStopIO(AudioServerPlugInDriverRef inDriver, AudioObjectID inId, UInt32 inClientID);
static OSStatus YfphGetZeroTimeStamp(AudioServerPlugInDriverRef inDriver, AudioObjectID inId,
                                     UInt32 inClientID, Float64* outSampleTime,
                                     UInt64* outHostTime, UInt64* outSeed);
static OSStatus YfphWillDoIOOperation(AudioServerPlugInDriverRef inDriver, AudioObjectID inId,
                                      UInt32 inClientID, UInt32 inOp, Boolean* outWillDo,
                                      Boolean* outWillDoInPlace);
static OSStatus YfphBeginIOOperation(AudioServerPlugInDriverRef inDriver, AudioObjectID inId,
                                     UInt32 inClientID, UInt32 inOp, UInt32 inFrames,
                                     const AudioServerPlugInIOCycleInfo* inCycle);
static OSStatus YfphDoIOOperation(AudioServerPlugInDriverRef inDriver, AudioObjectID inId,
                                  AudioObjectID inStreamID, UInt32 inClientID, UInt32 inOp,
                                  UInt32 inFrames, const AudioServerPlugInIOCycleInfo* inCycle,
                                  void* ioMainBuffer, void* ioSecondaryBuffer);
static OSStatus YfphEndIOOperation(AudioServerPlugInDriverRef inDriver, AudioObjectID inId,
                                   UInt32 inClientID, UInt32 inOp, UInt32 inFrames,
                                   const AudioServerPlugInIOCycleInfo* inCycle);

static AudioServerPlugInDriverInterface g_driver_vtbl = {
    NULL,
    YfphQueryInterface,
    YfphAddRef,
    YfphRelease,
    YfphInitialize,
    YfphCreateDevice,
    YfphDestroyDevice,
    YfphAddDeviceClient,
    YfphRemoveDeviceClient,
    YfphPerformDeviceConfigurationChange,
    YfphAbortDeviceConfigurationChange,
    YfphHasProperty,
    YfphIsPropertySettable,
    YfphGetPropertyDataSize,
    YfphGetPropertyData,
    YfphSetPropertyData,
    YfphStartIO,
    YfphStopIO,
    YfphGetZeroTimeStamp,
    YfphWillDoIOOperation,
    YfphBeginIOOperation,
    YfphDoIOOperation,
    YfphEndIOOperation,
};

static AudioServerPlugInDriverInterface* g_driver_ptr = &g_driver_vtbl;

void* YfphAudioDriverCreate(CFAllocatorRef inAllocator, CFUUIDRef inRequestedTypeUUID) {
    (void)inAllocator;
    if (CFEqual(inRequestedTypeUUID, kAudioServerPlugInTypeUUID)) {
        return &g_driver_ptr;
    }
    return NULL;
}

static HRESULT YfphQueryInterface(void* inDriver, REFIID inUUID, LPVOID* outInterface) {
    (void)inDriver;
    CFUUIDRef req = CFUUIDCreateFromUUIDBytes(NULL, inUUID);
    Boolean ok = CFEqual(req, IUnknownUUID) || CFEqual(req, kAudioServerPlugInDriverInterfaceUUID);
    CFRelease(req);
    if (!ok) {
        *outInterface = NULL;
        return E_NOINTERFACE;
    }
    atomic_fetch_add(&g_ref_count, 1);
    *outInterface = &g_driver_ptr;
    return S_OK;
}

static ULONG YfphAddRef(void* inDriver) {
    (void)inDriver;
    return atomic_fetch_add(&g_ref_count, 1) + 1;
}

static ULONG YfphRelease(void* inDriver) {
    (void)inDriver;
    uint32_t prev = atomic_fetch_sub(&g_ref_count, 1);
    return prev > 0 ? prev - 1 : 0;
}

static OSStatus YfphInitialize(AudioServerPlugInDriverRef inDriver, AudioServerPlugInHostRef inHost) {
    (void)inDriver;
    g_host = inHost;
    yfph_init_clock();
    memset(g_ring, 0, sizeof(g_ring));
    return noErr;
}

static OSStatus YfphCreateDevice(AudioServerPlugInDriverRef d, CFDictionaryRef desc,
                                 const AudioServerPlugInClientInfo* c, AudioObjectID* outId) {
    (void)d; (void)desc; (void)c; (void)outId;
    return kAudioHardwareUnsupportedOperationError;
}
static OSStatus YfphDestroyDevice(AudioServerPlugInDriverRef d, AudioObjectID id) {
    (void)d; (void)id;
    return kAudioHardwareUnsupportedOperationError;
}
static OSStatus YfphAddDeviceClient(AudioServerPlugInDriverRef d, AudioObjectID id,
                                    const AudioServerPlugInClientInfo* c) {
    (void)d; (void)id; (void)c;
    return noErr;
}
static OSStatus YfphRemoveDeviceClient(AudioServerPlugInDriverRef d, AudioObjectID id,
                                       const AudioServerPlugInClientInfo* c) {
    (void)d; (void)id; (void)c;
    return noErr;
}
static OSStatus YfphPerformDeviceConfigurationChange(AudioServerPlugInDriverRef d, AudioObjectID id,
                                                     UInt64 a, void* i) {
    (void)d; (void)id; (void)a; (void)i;
    return noErr;
}
static OSStatus YfphAbortDeviceConfigurationChange(AudioServerPlugInDriverRef d, AudioObjectID id,
                                                   UInt64 a, void* i) {
    (void)d; (void)id; (void)a; (void)i;
    return noErr;
}

static AudioStreamBasicDescription yfph_stream_format(void) {
    AudioStreamBasicDescription f;
    memset(&f, 0, sizeof(f));
    f.mSampleRate = YFPH_SAMPLE_RATE;
    f.mFormatID = kAudioFormatLinearPCM;
    f.mFormatFlags = kAudioFormatFlagIsFloat | kAudioFormatFlagsNativeEndian | kAudioFormatFlagIsPacked;
    f.mBytesPerPacket = sizeof(float);
    f.mFramesPerPacket = 1;
    f.mBytesPerFrame = sizeof(float);
    f.mChannelsPerFrame = 1;
    f.mBitsPerChannel = 32;
    return f;
}

static Boolean YfphHasProperty(AudioServerPlugInDriverRef d, AudioObjectID obj, pid_t pid,
                               const AudioObjectPropertyAddress* addr) {
    (void)d; (void)pid;
    if (!addr) return false;
    switch (obj) {
        case kObjectID_PlugIn:
            return addr->mSelector == kAudioObjectPropertyBaseClass ||
                   addr->mSelector == kAudioObjectPropertyClass ||
                   addr->mSelector == kAudioObjectPropertyOwner ||
                   addr->mSelector == kAudioObjectPropertyManufacturer ||
                   addr->mSelector == kAudioPlugInPropertyDeviceList ||
                   addr->mSelector == kAudioPlugInPropertyTranslateUIDToDevice ||
                   addr->mSelector == kAudioPlugInPropertyResourceBundle;
        case kObjectID_Device:
            return addr->mSelector == kAudioObjectPropertyBaseClass ||
                   addr->mSelector == kAudioObjectPropertyClass ||
                   addr->mSelector == kAudioObjectPropertyOwner ||
                   addr->mSelector == kAudioObjectPropertyName ||
                   addr->mSelector == kAudioObjectPropertyManufacturer ||
                   addr->mSelector == kAudioDevicePropertyDeviceUID ||
                   addr->mSelector == kAudioDevicePropertyModelUID ||
                   addr->mSelector == kAudioDevicePropertyTransportType ||
                   addr->mSelector == kAudioDevicePropertyRelatedDevices ||
                   addr->mSelector == kAudioDevicePropertyClockDomain ||
                   addr->mSelector == kAudioDevicePropertyDeviceIsAlive ||
                   addr->mSelector == kAudioDevicePropertyDeviceIsRunning ||
                   addr->mSelector == kAudioDevicePropertyDeviceCanBeDefaultDevice ||
                   addr->mSelector == kAudioDevicePropertyDeviceCanBeDefaultSystemDevice ||
                   addr->mSelector == kAudioDevicePropertyLatency ||
                   addr->mSelector == kAudioDevicePropertyStreams ||
                   addr->mSelector == kAudioDevicePropertySafetyOffset ||
                   addr->mSelector == kAudioDevicePropertyNominalSampleRate ||
                   addr->mSelector == kAudioDevicePropertyAvailableNominalSampleRates ||
                   addr->mSelector == kAudioDevicePropertyZeroTimeStampPeriod;
        case kObjectID_Stream_Input:
        case kObjectID_Stream_Output:
            return addr->mSelector == kAudioObjectPropertyBaseClass ||
                   addr->mSelector == kAudioObjectPropertyClass ||
                   addr->mSelector == kAudioObjectPropertyOwner ||
                   addr->mSelector == kAudioStreamPropertyIsActive ||
                   addr->mSelector == kAudioStreamPropertyDirection ||
                   addr->mSelector == kAudioStreamPropertyTerminalType ||
                   addr->mSelector == kAudioStreamPropertyStartingChannel ||
                   addr->mSelector == kAudioStreamPropertyLatency ||
                   addr->mSelector == kAudioStreamPropertyVirtualFormat ||
                   addr->mSelector == kAudioStreamPropertyPhysicalFormat ||
                   addr->mSelector == kAudioStreamPropertyAvailableVirtualFormats ||
                   addr->mSelector == kAudioStreamPropertyAvailablePhysicalFormats;
        default:
            return false;
    }
}

static OSStatus YfphIsPropertySettable(AudioServerPlugInDriverRef d, AudioObjectID obj, pid_t pid,
                                      const AudioObjectPropertyAddress* addr, Boolean* outSettable) {
    (void)d; (void)obj; (void)pid; (void)addr;
    *outSettable = false;
    return noErr;
}

static OSStatus YfphGetPropertyDataSize(AudioServerPlugInDriverRef d, AudioObjectID obj, pid_t pid,
                                        const AudioObjectPropertyAddress* addr, UInt32 qSize,
                                        const void* qData, UInt32* outSize) {
    (void)d; (void)pid; (void)qSize; (void)qData;
    switch (addr->mSelector) {
        case kAudioObjectPropertyName:
        case kAudioObjectPropertyManufacturer:
        case kAudioDevicePropertyDeviceUID:
        case kAudioDevicePropertyModelUID:
        case kAudioPlugInPropertyResourceBundle:
            *outSize = sizeof(CFStringRef);
            return noErr;
        case kAudioDevicePropertyNominalSampleRate:
            *outSize = sizeof(Float64);
            return noErr;
        case kAudioDevicePropertyAvailableNominalSampleRates:
            *outSize = sizeof(AudioValueRange);
            return noErr;
        case kAudioDevicePropertyStreams:
            if (addr->mScope == kAudioObjectPropertyScopeInput ||
                addr->mScope == kAudioObjectPropertyScopeOutput) {
                *outSize = sizeof(AudioObjectID);
            } else {
                *outSize = 2 * sizeof(AudioObjectID);
            }
            return noErr;
        case kAudioStreamPropertyVirtualFormat:
        case kAudioStreamPropertyPhysicalFormat:
            *outSize = sizeof(AudioStreamBasicDescription);
            return noErr;
        case kAudioStreamPropertyAvailableVirtualFormats:
        case kAudioStreamPropertyAvailablePhysicalFormats:
            *outSize = sizeof(AudioStreamRangedDescription);
            return noErr;
        default:
            *outSize = sizeof(UInt32);
            return noErr;
    }
}

static OSStatus YfphGetPropertyData(AudioServerPlugInDriverRef d, AudioObjectID obj, pid_t pid,
                                    const AudioObjectPropertyAddress* addr, UInt32 qSize,
                                    const void* qData, UInt32 inSize, UInt32* outSize, void* outData) {
    (void)d; (void)pid; (void)qSize; (void)qData; (void)inSize;
    switch (addr->mSelector) {
        case kAudioObjectPropertyName:
            *(CFStringRef*)outData = CFSTR("yfph Mic");
            *outSize = sizeof(CFStringRef);
            return noErr;
        case kAudioObjectPropertyManufacturer:
            *(CFStringRef*)outData = CFSTR("yfph");
            *outSize = sizeof(CFStringRef);
            return noErr;
        case kAudioDevicePropertyDeviceUID:
            *(CFStringRef*)outData = CFSTR("io.github.qap1.yfph.mic");
            *outSize = sizeof(CFStringRef);
            return noErr;
        case kAudioDevicePropertyModelUID:
            *(CFStringRef*)outData = CFSTR("yfph-virtual-mic-1");
            *outSize = sizeof(CFStringRef);
            return noErr;
        case kAudioPlugInPropertyResourceBundle:
            *(CFStringRef*)outData = CFSTR("");
            *outSize = sizeof(CFStringRef);
            return noErr;
        case kAudioPlugInPropertyDeviceList:
        case kAudioDevicePropertyRelatedDevices:
            *(AudioObjectID*)outData = kObjectID_Device;
            *outSize = sizeof(AudioObjectID);
            return noErr;
        case kAudioPlugInPropertyTranslateUIDToDevice:
            *(AudioObjectID*)outData = kObjectID_Device;
            *outSize = sizeof(AudioObjectID);
            return noErr;
        case kAudioDevicePropertyStreams: {
            AudioObjectID* list = (AudioObjectID*)outData;
            if (addr->mScope == kAudioObjectPropertyScopeInput) {
                list[0] = kObjectID_Stream_Input;
                *outSize = sizeof(AudioObjectID);
            } else if (addr->mScope == kAudioObjectPropertyScopeOutput) {
                list[0] = kObjectID_Stream_Output;
                *outSize = sizeof(AudioObjectID);
            } else {
                list[0] = kObjectID_Stream_Input;
                list[1] = kObjectID_Stream_Output;
                *outSize = 2 * sizeof(AudioObjectID);
            }
            return noErr;
        }
        case kAudioDevicePropertyNominalSampleRate:
            *(Float64*)outData = YFPH_SAMPLE_RATE;
            *outSize = sizeof(Float64);
            return noErr;
        case kAudioDevicePropertyAvailableNominalSampleRates: {
            AudioValueRange r = {YFPH_SAMPLE_RATE, YFPH_SAMPLE_RATE};
            *(AudioValueRange*)outData = r;
            *outSize = sizeof(AudioValueRange);
            return noErr;
        }
        case kAudioDevicePropertyZeroTimeStampPeriod:
            *(UInt32*)outData = 480;
            *outSize = sizeof(UInt32);
            return noErr;
        case kAudioDevicePropertyDeviceIsAlive:
        case kAudioDevicePropertyDeviceCanBeDefaultDevice:
        case kAudioDevicePropertyDeviceCanBeDefaultSystemDevice:
        case kAudioStreamPropertyIsActive:
        case kAudioStreamPropertyStartingChannel:
            *(UInt32*)outData = 1;
            *outSize = sizeof(UInt32);
            return noErr;
        case kAudioDevicePropertyDeviceIsRunning:
            *(UInt32*)outData = atomic_load(&g_io_clients) > 0 ? 1 : 0;
            *outSize = sizeof(UInt32);
            return noErr;
        case kAudioDevicePropertyTransportType:
            *(UInt32*)outData = kAudioDeviceTransportTypeVirtual;
            *outSize = sizeof(UInt32);
            return noErr;
        case kAudioStreamPropertyDirection:
            *(UInt32*)outData = (obj == kObjectID_Stream_Input) ? 1 : 0;
            *outSize = sizeof(UInt32);
            return noErr;
        case kAudioStreamPropertyTerminalType:
            *(UInt32*)outData = (obj == kObjectID_Stream_Input)
                                    ? kAudioStreamTerminalTypeMicrophone
                                    : kAudioStreamTerminalTypeSpeaker;
            *outSize = sizeof(UInt32);
            return noErr;
        case kAudioStreamPropertyVirtualFormat:
        case kAudioStreamPropertyPhysicalFormat:
            *(AudioStreamBasicDescription*)outData = yfph_stream_format();
            *outSize = sizeof(AudioStreamBasicDescription);
            return noErr;
        case kAudioStreamPropertyAvailableVirtualFormats:
        case kAudioStreamPropertyAvailablePhysicalFormats: {
            AudioStreamRangedDescription rd;
            rd.mFormat = yfph_stream_format();
            rd.mSampleRateRange.mMinimum = YFPH_SAMPLE_RATE;
            rd.mSampleRateRange.mMaximum = YFPH_SAMPLE_RATE;
            *(AudioStreamRangedDescription*)outData = rd;
            *outSize = sizeof(AudioStreamRangedDescription);
            return noErr;
        }
        default:
            *(UInt32*)outData = 0;
            *outSize = sizeof(UInt32);
            return noErr;
    }
}

static OSStatus YfphSetPropertyData(AudioServerPlugInDriverRef d, AudioObjectID obj, pid_t pid,
                                    const AudioObjectPropertyAddress* addr, UInt32 qSize,
                                    const void* qData, UInt32 inSize, const void* inData) {
    (void)d; (void)obj; (void)pid; (void)addr; (void)qSize; (void)qData; (void)inSize; (void)inData;
    return kAudioHardwareUnsupportedOperationError;
}

static OSStatus YfphStartIO(AudioServerPlugInDriverRef d, AudioObjectID id, UInt32 client) {
    (void)d; (void)id; (void)client;
    pthread_mutex_lock(&g_state_lock);
    if (atomic_fetch_add(&g_io_clients, 1) == 0) {
        g_anchor_host_time = mach_absolute_time();
        atomic_store(&g_write_idx, 0);
        atomic_store(&g_read_idx, 0);
        memset(g_ring, 0, sizeof(g_ring));
    }
    pthread_mutex_unlock(&g_state_lock);
    return noErr;
}

static OSStatus YfphStopIO(AudioServerPlugInDriverRef d, AudioObjectID id, UInt32 client) {
    (void)d; (void)id; (void)client;
    pthread_mutex_lock(&g_state_lock);
    uint32_t prev = atomic_load(&g_io_clients);
    if (prev > 0) atomic_store(&g_io_clients, prev - 1);
    pthread_mutex_unlock(&g_state_lock);
    return noErr;
}

static OSStatus YfphGetZeroTimeStamp(AudioServerPlugInDriverRef d, AudioObjectID id, UInt32 client,
                                     Float64* outSampleTime, UInt64* outHostTime, UInt64* outSeed) {
    (void)d; (void)id; (void)client;
    uint64_t now = mach_absolute_time();
    double ticks_per_period = g_host_ticks_per_frame * 480.0;
    uint64_t periods = (uint64_t)((double)(now - g_anchor_host_time) / ticks_per_period);
    *outSampleTime = (Float64)(periods * 480ULL);
    *outHostTime = g_anchor_host_time + (UInt64)((double)periods * ticks_per_period);
    *outSeed = 1;
    return noErr;
}

static OSStatus YfphWillDoIOOperation(AudioServerPlugInDriverRef d, AudioObjectID id, UInt32 client,
                                      UInt32 op, Boolean* outWillDo, Boolean* outInPlace) {
    (void)d; (void)id; (void)client;
    Boolean supported = (op == kAudioServerPlugInIOOperationReadInput ||
                         op == kAudioServerPlugInIOOperationWriteMix);
    *outWillDo = supported;
    *outInPlace = true;
    return noErr;
}

static OSStatus YfphBeginIOOperation(AudioServerPlugInDriverRef d, AudioObjectID id, UInt32 c,
                                     UInt32 op, UInt32 n, const AudioServerPlugInIOCycleInfo* info) {
    (void)d; (void)id; (void)c; (void)op; (void)n; (void)info;
    return noErr;
}

static OSStatus YfphDoIOOperation(AudioServerPlugInDriverRef d, AudioObjectID id,
                                  AudioObjectID stream, UInt32 client, UInt32 op, UInt32 frames,
                                  const AudioServerPlugInIOCycleInfo* info, void* ioMain,
                                  void* ioSecondary) {
    (void)d; (void)id; (void)stream; (void)client; (void)info; (void)ioSecondary;
    float* samples = (float*)ioMain;
    if (op == kAudioServerPlugInIOOperationWriteMix) {
        uint32_t w = atomic_load_explicit(&g_write_idx, memory_order_relaxed);
        for (UInt32 i = 0; i < frames; ++i) {
            g_ring[(w + i) & YFPH_RING_MASK] = samples[i];
        }
        atomic_store_explicit(&g_write_idx, w + frames, memory_order_release);
    } else if (op == kAudioServerPlugInIOOperationReadInput) {
        uint32_t r = atomic_load_explicit(&g_read_idx, memory_order_relaxed);
        uint32_t w = atomic_load_explicit(&g_write_idx, memory_order_acquire);
        uint32_t avail = w - r;
        if (avail > YFPH_RING_FRAMES) {
            r = w - frames;
            avail = frames;
        }
        for (UInt32 i = 0; i < frames; ++i) {
            if (i < avail) {
                samples[i] = g_ring[(r + i) & YFPH_RING_MASK];
            } else {
                samples[i] = 0.0f;
            }
        }
        atomic_store_explicit(&g_read_idx, r + (avail < frames ? avail : frames), memory_order_release);
    }
    return noErr;
}

static OSStatus YfphEndIOOperation(AudioServerPlugInDriverRef d, AudioObjectID id, UInt32 c,
                                   UInt32 op, UInt32 n, const AudioServerPlugInIOCycleInfo* info) {
    (void)d; (void)id; (void)c; (void)op; (void)n; (void)info;
    return noErr;
}
