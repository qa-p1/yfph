// SPDX-License-Identifier: MIT
// "yfph Mic" for macOS: a device whose output side is filled by yfph and whose input side every app
// can choose as its microphone. Written against Apple's public AudioServerPlugIn interface.
//
// Sound is mono, 48 kHz, 32-bit float. What is written for a moment is heard at that same moment by
// all apps that listen, and there is silence wherever nothing was written.

#include <CoreAudio/AudioServerPlugIn.h>
#include <CoreFoundation/CoreFoundation.h>
#include <mach/mach_time.h>
#include <math.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdbool.h>
#include <string.h>

enum { PLUGIN = kAudioObjectPlugInObject, DEVICE = 2, INPUT = 3, OUTPUT = 4 };

#define RATE 48000.0
// Also how often the clock gets a stamp. Apple asks for more than 10923 frames.
#define FRAMES 16384

static float ring[FRAMES];
// The time in frames up to which the ring is filled.
static _Atomic int64_t filled;
static UInt32 running;
static UInt64 began;
static double ticks_a_frame;
static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static _Atomic UInt32 holders = 1;

static AudioServerPlugInDriverRef driver(void);

// MARK: What the device is

typedef struct {
    UInt32 size;
    union {
        UInt32 number;
        AudioObjectID ids[2];
        AudioClassID class_id;
        CFStringRef text;
        Float64 rate;
        AudioValueRange range;
        AudioStreamBasicDescription format;
        AudioStreamRangedDescription formats;
        UInt32 stereo[2];
        AudioChannelLayout layout;
    } is;
} Answer;

static AudioStreamBasicDescription sound(void) {
    AudioStreamBasicDescription f = {0};
    f.mSampleRate = RATE;
    f.mFormatID = kAudioFormatLinearPCM;
    f.mFormatFlags = kAudioFormatFlagIsFloat | kAudioFormatFlagsNativeEndian | kAudioFormatFlagIsPacked;
    f.mBytesPerPacket = f.mBytesPerFrame = sizeof(float);
    f.mFramesPerPacket = f.mChannelsPerFrame = 1;
    f.mBitsPerChannel = 32;
    return f;
}

#define SAY(field, value)                      \
    do {                                       \
        a->is.field = (value);                 \
        a->size = (UInt32)sizeof(a->is.field); \
        return true;                           \
    } while (0)

// The streams of the device in one direction, or both.
static bool streams(Answer* a, AudioObjectPropertyScope scope) {
    UInt32 n = 0;
    if (scope != kAudioObjectPropertyScopeOutput) a->is.ids[n++] = INPUT;
    if (scope != kAudioObjectPropertyScopeInput) a->is.ids[n++] = OUTPUT;
    a->size = n * (UInt32)sizeof(AudioObjectID);
    return true;
}

static bool of_plugin(Answer* a, const AudioObjectPropertyAddress* q, UInt32 more, const void* with) {
    switch (q->mSelector) {
        case kAudioObjectPropertyBaseClass: SAY(class_id, kAudioObjectClassID);
        case kAudioObjectPropertyClass: SAY(class_id, kAudioPlugInClassID);
        case kAudioObjectPropertyOwner: SAY(number, kAudioObjectUnknown);
        case kAudioObjectPropertyManufacturer: SAY(text, CFSTR("yfph"));
        case kAudioObjectPropertyOwnedObjects:
        case kAudioPlugInPropertyDeviceList: SAY(number, DEVICE);
        case kAudioPlugInPropertyBoxList:
            a->size = 0;
            return true;
        case kAudioPlugInPropertyTranslateUIDToBox: SAY(number, kAudioObjectUnknown);
        case kAudioPlugInPropertyTranslateUIDToDevice: {
            // Without a question this only asks how big the answer is.
            CFStringRef id = more == sizeof(CFStringRef) && with ? *(const CFStringRef*)with : NULL;
            bool ours = id && CFStringCompare(id, CFSTR("io.github.qap1.yfph.mic"), 0) == kCFCompareEqualTo;
            SAY(number, ours ? DEVICE : kAudioObjectUnknown);
        }
        case kAudioPlugInPropertyResourceBundle: SAY(text, CFSTR(""));
        default: return false;
    }
}

static bool of_device(Answer* a, const AudioObjectPropertyAddress* q) {
    switch (q->mSelector) {
        case kAudioObjectPropertyBaseClass: SAY(class_id, kAudioObjectClassID);
        case kAudioObjectPropertyClass: SAY(class_id, kAudioDeviceClassID);
        case kAudioObjectPropertyOwner: SAY(number, PLUGIN);
        case kAudioObjectPropertyName: SAY(text, CFSTR("yfph Mic"));
        case kAudioObjectPropertyManufacturer: SAY(text, CFSTR("yfph"));
        case kAudioDevicePropertyDeviceUID: SAY(text, CFSTR("io.github.qap1.yfph.mic"));
        case kAudioDevicePropertyModelUID: SAY(text, CFSTR("io.github.qap1.yfph.mic.model"));
        case kAudioDevicePropertyTransportType: SAY(number, kAudioDeviceTransportTypeVirtual);
        case kAudioDevicePropertyRelatedDevices: SAY(number, DEVICE);
        case kAudioDevicePropertyClockDomain: SAY(number, 0);
        case kAudioDevicePropertyDeviceIsAlive: SAY(number, 1);
        case kAudioDevicePropertyDeviceIsRunning: {
            pthread_mutex_lock(&lock);
            UInt32 on = running > 0;
            pthread_mutex_unlock(&lock);
            SAY(number, on);
        }
        // Only the microphone side can be chosen in the settings. Nobody should play music into it.
        case kAudioDevicePropertyDeviceCanBeDefaultDevice:
            SAY(number, q->mScope == kAudioObjectPropertyScopeInput);
        case kAudioDevicePropertyDeviceCanBeDefaultSystemDevice: SAY(number, 0);
        case kAudioDevicePropertyLatency:
        case kAudioDevicePropertySafetyOffset:
        case kAudioDevicePropertyIsHidden: SAY(number, 0);
        case kAudioObjectPropertyOwnedObjects:
        case kAudioDevicePropertyStreams: return streams(a, q->mScope);
        case kAudioObjectPropertyControlList:
            a->size = 0;
            return true;
        case kAudioDevicePropertyNominalSampleRate: SAY(rate, RATE);
        case kAudioDevicePropertyAvailableNominalSampleRates: SAY(range, ((AudioValueRange){RATE, RATE}));
        case kAudioDevicePropertyPreferredChannelsForStereo:
            a->is.stereo[0] = a->is.stereo[1] = 1;
            a->size = sizeof(a->is.stereo);
            return true;
        case kAudioDevicePropertyPreferredChannelLayout: {
            AudioChannelLayout l = {0};
            l.mChannelLayoutTag = kAudioChannelLayoutTag_Mono;
            SAY(layout, l);
        }
        case kAudioDevicePropertyZeroTimeStampPeriod: SAY(number, FRAMES);
        default: return false;
    }
}

static bool of_stream(Answer* a, bool input, const AudioObjectPropertyAddress* q) {
    switch (q->mSelector) {
        case kAudioObjectPropertyBaseClass: SAY(class_id, kAudioObjectClassID);
        case kAudioObjectPropertyClass: SAY(class_id, kAudioStreamClassID);
        case kAudioObjectPropertyOwner: SAY(number, DEVICE);
        case kAudioObjectPropertyOwnedObjects:
            a->size = 0;
            return true;
        case kAudioStreamPropertyIsActive: SAY(number, 1);
        case kAudioStreamPropertyDirection: SAY(number, input);
        case kAudioStreamPropertyTerminalType:
            SAY(number, input ? kAudioStreamTerminalTypeMicrophone : kAudioStreamTerminalTypeLine);
        case kAudioStreamPropertyStartingChannel: SAY(number, 1);
        case kAudioStreamPropertyLatency: SAY(number, 0);
        case kAudioStreamPropertyVirtualFormat:
        case kAudioStreamPropertyPhysicalFormat: SAY(format, sound());
        case kAudioStreamPropertyAvailableVirtualFormats:
        case kAudioStreamPropertyAvailablePhysicalFormats:
            SAY(formats, ((AudioStreamRangedDescription){sound(), {RATE, RATE}}));
        default: return false;
    }
}

static bool answer(Answer* a, AudioObjectID id, const AudioObjectPropertyAddress* q, UInt32 more,
                   const void* with) {
    memset(a, 0, sizeof *a);
    if (!q) return false;
    switch (id) {
        case PLUGIN: return of_plugin(a, q, more, with);
        case DEVICE: return of_device(a, q);
        case INPUT: return of_stream(a, true, q);
        case OUTPUT: return of_stream(a, false, q);
        default: return false;
    }
}

static bool known(AudioObjectID id) { return id == PLUGIN || (id >= DEVICE && id <= OUTPUT); }

static Boolean has(AudioServerPlugInDriverRef d, AudioObjectID id, pid_t pid,
                   const AudioObjectPropertyAddress* q) {
    (void)d, (void)pid;
    Answer a;
    return answer(&a, id, q, 0, NULL);
}

static OSStatus can_set(AudioServerPlugInDriverRef d, AudioObjectID id, pid_t pid,
                        const AudioObjectPropertyAddress* q, Boolean* out) {
    (void)d, (void)pid;
    Answer a;
    if (!out) return kAudioHardwareIllegalOperationError;
    if (!known(id)) return kAudioHardwareBadObjectError;
    if (!answer(&a, id, q, 0, NULL)) return kAudioHardwareUnknownPropertyError;
    *out = false;
    return noErr;
}

static OSStatus size_of(AudioServerPlugInDriverRef d, AudioObjectID id, pid_t pid,
                        const AudioObjectPropertyAddress* q, UInt32 more, const void* with, UInt32* out) {
    (void)d, (void)pid;
    Answer a;
    if (!out) return kAudioHardwareIllegalOperationError;
    if (!known(id)) return kAudioHardwareBadObjectError;
    if (!answer(&a, id, q, more, with)) return kAudioHardwareUnknownPropertyError;
    *out = a.size;
    return noErr;
}

static OSStatus get(AudioServerPlugInDriverRef d, AudioObjectID id, pid_t pid,
                    const AudioObjectPropertyAddress* q, UInt32 more, const void* with, UInt32 room,
                    UInt32* size, void* out) {
    (void)d, (void)pid;
    Answer a;
    if (!size || !out) return kAudioHardwareIllegalOperationError;
    if (!known(id)) return kAudioHardwareBadObjectError;
    if (!answer(&a, id, q, more, with)) return kAudioHardwareUnknownPropertyError;
    if (room < a.size) {
        // A shorter list is fine, half of a value is not.
        const bool list = q->mSelector == kAudioDevicePropertyStreams || q->mSelector == kAudioObjectPropertyOwnedObjects;
        if (!list) return kAudioHardwareBadPropertySizeError;
        a.size = room / (UInt32)sizeof(AudioObjectID) * (UInt32)sizeof(AudioObjectID);
    }
    memcpy(out, &a.is, a.size);
    *size = a.size;
    return noErr;
}

static OSStatus set(AudioServerPlugInDriverRef d, AudioObjectID id, pid_t pid,
                    const AudioObjectPropertyAddress* q, UInt32 more, const void* with, UInt32 size,
                    const void* in) {
    (void)d, (void)pid, (void)more, (void)with, (void)size, (void)in;
    Answer a;
    if (!known(id)) return kAudioHardwareBadObjectError;
    return answer(&a, id, q, 0, NULL) ? kAudioHardwareUnsupportedOperationError
                                      : kAudioHardwareUnknownPropertyError;
}

// MARK: Sound

static OSStatus start(AudioServerPlugInDriverRef d, AudioObjectID id, UInt32 client) {
    (void)d, (void)client;
    if (id != DEVICE) return kAudioHardwareBadObjectError;
    pthread_mutex_lock(&lock);
    if (running++ == 0) {
        began = mach_absolute_time();
        memset(ring, 0, sizeof ring);
        atomic_store(&filled, 0);
    }
    pthread_mutex_unlock(&lock);
    return noErr;
}

static OSStatus stop(AudioServerPlugInDriverRef d, AudioObjectID id, UInt32 client) {
    (void)d, (void)client;
    if (id != DEVICE) return kAudioHardwareBadObjectError;
    pthread_mutex_lock(&lock);
    if (running) --running;
    pthread_mutex_unlock(&lock);
    return noErr;
}

static OSStatus stamp(AudioServerPlugInDriverRef d, AudioObjectID id, UInt32 client, Float64* frame,
                      UInt64* host, UInt64* seed) {
    (void)d, (void)client;
    if (id != DEVICE) return kAudioHardwareBadObjectError;
    const double each = ticks_a_frame * FRAMES;
    const UInt64 n = (UInt64)((double)(mach_absolute_time() - began) / each);
    *frame = (Float64)(n * FRAMES);
    *host = began + (UInt64)((double)n * each);
    *seed = 1;
    return noErr;
}

static OSStatus will(AudioServerPlugInDriverRef d, AudioObjectID id, UInt32 client, UInt32 op, Boolean* yes,
                     Boolean* in_place) {
    (void)d, (void)client;
    if (id != DEVICE) return kAudioHardwareBadObjectError;
    if (yes) *yes = op == kAudioServerPlugInIOOperationReadInput || op == kAudioServerPlugInIOOperationWriteMix;
    if (in_place) *in_place = true;
    return noErr;
}

static void put(int64_t at, const float* from, UInt32 n) {
    const int64_t end = atomic_load_explicit(&filled, memory_order_relaxed);
    // Whatever was skipped is silence, not what was there a third of a second before.
    for (int64_t t = end > at - FRAMES ? end : at - FRAMES; t < at; ++t) {
        if (t >= 0) ring[t % FRAMES] = 0;
    }
    for (UInt32 i = 0; i < n; ++i) ring[(at + i) % FRAMES] = from[i];
    atomic_store_explicit(&filled, at + n, memory_order_release);
}

static void take(int64_t at, float* to, UInt32 n) {
    const int64_t end = atomic_load_explicit(&filled, memory_order_acquire);
    for (UInt32 i = 0; i < n; ++i) {
        const int64_t t = at + i;
        to[i] = t >= 0 && t < end && t >= end - FRAMES ? ring[t % FRAMES] : 0;
    }
}

static OSStatus io(AudioServerPlugInDriverRef d, AudioObjectID id, AudioObjectID stream, UInt32 client,
                   UInt32 op, UInt32 frames, const AudioServerPlugInIOCycleInfo* cycle, void* main, void* second) {
    (void)d, (void)stream, (void)client, (void)second;
    if (id != DEVICE) return kAudioHardwareBadObjectError;
    if (!main || !cycle || frames > FRAMES) return noErr;
    if (op == kAudioServerPlugInIOOperationWriteMix) {
        const double at = cycle->mOutputTime.mSampleTime;
        if (at >= 0) put(llround(at), main, frames);
    } else if (op == kAudioServerPlugInIOOperationReadInput) {
        take(llround(cycle->mInputTime.mSampleTime), main, frames);
    }
    return noErr;
}

static OSStatus io_edge(AudioServerPlugInDriverRef d, AudioObjectID id, UInt32 client, UInt32 op, UInt32 frames,
                        const AudioServerPlugInIOCycleInfo* cycle) {
    (void)d, (void)client, (void)op, (void)frames, (void)cycle;
    return id == DEVICE ? noErr : kAudioHardwareBadObjectError;
}

// MARK: The plug-in itself

static OSStatus init(AudioServerPlugInDriverRef d, AudioServerPlugInHostRef host) {
    (void)d, (void)host;
    mach_timebase_info_data_t t;
    mach_timebase_info(&t);
    ticks_a_frame = 1e9 * t.denom / t.numer / RATE;
    return noErr;
}

static OSStatus no_new_device(AudioServerPlugInDriverRef d, CFDictionaryRef about,
                              const AudioServerPlugInClientInfo* client, AudioObjectID* out) {
    (void)d, (void)about, (void)client, (void)out;
    return kAudioHardwareUnsupportedOperationError;
}
static OSStatus no_end(AudioServerPlugInDriverRef d, AudioObjectID id) {
    (void)d, (void)id;
    return kAudioHardwareUnsupportedOperationError;
}
static OSStatus client_change(AudioServerPlugInDriverRef d, AudioObjectID id,
                              const AudioServerPlugInClientInfo* client) {
    (void)d, (void)client;
    return id == DEVICE ? noErr : kAudioHardwareBadObjectError;
}
static OSStatus config_change(AudioServerPlugInDriverRef d, AudioObjectID id, UInt64 what, void* info) {
    (void)d, (void)what, (void)info;
    return id == DEVICE ? noErr : kAudioHardwareBadObjectError;
}

static HRESULT query(void* d, REFIID iid, LPVOID* out) {
    (void)d;
    if (!out) return E_POINTER;
    CFUUIDRef asked = CFUUIDCreateFromUUIDBytes(NULL, iid);
    const bool ours = CFEqual(asked, IUnknownUUID) || CFEqual(asked, kAudioServerPlugInDriverInterfaceUUID);
    CFRelease(asked);
    *out = ours ? (LPVOID)driver() : NULL;
    if (!ours) return E_NOINTERFACE;
    atomic_fetch_add(&holders, 1);
    return S_OK;
}
static ULONG hold(void* d) {
    (void)d;
    return atomic_fetch_add(&holders, 1) + 1;
}
static ULONG let_go(void* d) {
    (void)d;
    return atomic_fetch_sub(&holders, 1) - 1;
}

static AudioServerPlugInDriverInterface table = {
    NULL,  query,    hold,          let_go,        init,          no_new_device, no_end,  client_change,
    client_change, config_change, config_change, has,     can_set,       size_of,       get,     set,
    start, stop,     stamp,         will,          io_edge,       io,            io_edge,
};
static AudioServerPlugInDriverInterface* table_at = &table;
static AudioServerPlugInDriverRef driver(void) { return &table_at; }

__attribute__((visibility("default"))) void* YfphAudioDriverCreate(CFAllocatorRef a, CFUUIDRef type) {
    (void)a;
    return CFEqual(type, kAudioServerPlugInTypeUUID) ? driver() : NULL;
}
