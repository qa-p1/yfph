// SPDX-License-Identifier: MIT
// Uses the driver the way macOS does, without installing it: every property has to be as big as it
// says, and sound has to come out where it went in.
#include <CoreAudio/AudioServerPlugIn.h>
#include <CoreFoundation/CoreFoundation.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

void* YfphAudioDriverCreate(CFAllocatorRef a, CFUUIDRef type);

#define CHECK(x)                                                   \
    do {                                                           \
        if (!(x)) {                                                \
            printf("FAILED line %d: %s\n", __LINE__, #x);          \
            exit(1);                                               \
        }                                                          \
    } while (0)

static AudioServerPlugInDriverRef d;

static UInt32 read_it(AudioObjectID id, UInt32 what, UInt32 scope, void* to, UInt32 room) {
    AudioObjectPropertyAddress q = {what, scope, 0};
    CHECK((*d)->HasProperty(d, id, 0, &q));
    UInt32 size = 0, got = 0;
    CHECK((*d)->GetPropertyDataSize(d, id, 0, &q, 0, NULL, &size) == noErr);
    CHECK(size <= room);
    memset(to, 0xee, room);
    CHECK((*d)->GetPropertyData(d, id, 0, &q, 0, NULL, size, &got, to) == noErr);
    CHECK(got == size);
    CHECK(size == room || ((unsigned char*)to)[size] == 0xee);
    return size;
}
static UInt32 number(AudioObjectID id, UInt32 what, UInt32 scope) {
    UInt32 v = 0;
    CHECK(read_it(id, what, scope, &v, sizeof v) == sizeof v);
    return v;
}

int main(void) {
    d = YfphAudioDriverCreate(NULL, kAudioServerPlugInTypeUUID);
    CHECK(d);
    AudioServerPlugInDriverRef same = NULL;
    CHECK((*d)->QueryInterface(d, CFUUIDGetUUIDBytes(kAudioServerPlugInDriverInterfaceUUID), (LPVOID*)&same) == S_OK);
    CHECK(same == d);
    CHECK((*d)->Initialize(d, NULL) == noErr);

    const UInt32 G = kAudioObjectPropertyScopeGlobal, I = kAudioObjectPropertyScopeInput,
                 O = kAudioObjectPropertyScopeOutput;
    const UInt32 plug = kAudioObjectPlugInObject;
    CHECK(number(plug, kAudioObjectPropertyClass, G) == kAudioPlugInClassID);
    const AudioObjectID mic = number(plug, kAudioPlugInPropertyDeviceList, G);
    CHECK(number(mic, kAudioObjectPropertyClass, G) == kAudioDeviceClassID);
    CHECK(number(mic, kAudioObjectPropertyOwner, G) == plug);
    CHECK(number(mic, kAudioDevicePropertyDeviceCanBeDefaultDevice, I) == 1);
    CHECK(number(mic, kAudioDevicePropertyDeviceCanBeDefaultDevice, O) == 0);
    AudioObjectID both[2], in, out;
    CHECK(read_it(mic, kAudioDevicePropertyStreams, G, both, sizeof both) == sizeof both);
    CHECK(read_it(mic, kAudioDevicePropertyStreams, I, &in, sizeof in) == sizeof in);
    CHECK(read_it(mic, kAudioDevicePropertyStreams, O, &out, sizeof out) == sizeof out);
    CHECK(both[0] == in && both[1] == out);
    CHECK(number(in, kAudioStreamPropertyDirection, G) == 1 && number(out, kAudioStreamPropertyDirection, G) == 0);
    CHECK(number(in, kAudioObjectPropertyClass, G) == kAudioStreamClassID);
    AudioStreamBasicDescription f;
    CHECK(read_it(in, kAudioStreamPropertyVirtualFormat, G, &f, sizeof f) == sizeof f);
    CHECK(f.mSampleRate == 48000 && f.mChannelsPerFrame == 1);

    // The device is found by its name for machines, and nothing else is.
    AudioObjectPropertyAddress q = {kAudioPlugInPropertyTranslateUIDToDevice, G, 0};
    CFStringRef uid;
    read_it(mic, kAudioDevicePropertyDeviceUID, G, &uid, sizeof uid);
    AudioObjectID found = 0;
    UInt32 got = 0;
    CHECK((*d)->GetPropertyData(d, plug, 0, &q, sizeof uid, &uid, 4, &got, &found) == noErr && found == mic);
    CFStringRef other = CFSTR("something else");
    CHECK((*d)->GetPropertyData(d, plug, 0, &q, sizeof other, &other, 4, &got, &found) == noErr && !found);

    // Unknown questions and too small answers are errors, never made-up numbers.
    AudioObjectPropertyAddress odd = {'what', G, 0};
    CHECK(!(*d)->HasProperty(d, mic, 0, &odd));
    CHECK((*d)->GetPropertyData(d, mic, 0, &odd, 0, NULL, 4, &got, &found) == kAudioHardwareUnknownPropertyError);
    AudioObjectPropertyAddress rate = {kAudioDevicePropertyNominalSampleRate, G, 0};
    CHECK((*d)->GetPropertyData(d, mic, 0, &rate, 0, NULL, 4, &got, &found) == kAudioHardwareBadPropertySizeError);
    CHECK((*d)->GetPropertyData(d, 99, 0, &rate, 0, NULL, 8, &got, &found) == kAudioHardwareBadObjectError);

    // Two apps listen while yfph speaks.
    CHECK((*d)->StartIO(d, mic, 1) == noErr && (*d)->StartIO(d, mic, 2) == noErr);
    CHECK(number(mic, kAudioDevicePropertyDeviceIsRunning, G) == 1);
    Float64 at = -1;
    UInt64 host = 0, seed = 0;
    CHECK((*d)->GetZeroTimeStamp(d, mic, 1, &at, &host, &seed) == noErr && at == 0 && host > 0);
    float speak[512], hear[512];
    AudioServerPlugInIOCycleInfo c;
    memset(&c, 0, sizeof c);
    for (int n = 0; n < 200; ++n) {
        // From the 150th round on, yfph is quiet.
        for (int i = 0; i < 512; ++i) speak[i] = (float)(n * 512 + i + 1);
        c.mOutputTime.mSampleTime = n * 512 + 1024;
        c.mInputTime.mSampleTime = n * 512 - 512;
        if (n < 150) {
            CHECK((*d)->DoIOOperation(d, mic, out, 1, kAudioServerPlugInIOOperationWriteMix, 512, &c, speak, NULL) == noErr);
        }
        for (int app = 0; app < 2; ++app) {
            CHECK((*d)->DoIOOperation(d, mic, in, 1, kAudioServerPlugInIOOperationReadInput, 512, &c, hear, NULL) == noErr);
            // Three rounds later, and nothing before or after.
            const int from = n - 3;
            const float want = from >= 0 && from < 150 ? (float)(from * 512 + 1) : 0;
            CHECK(hear[0] == want && hear[511] == (want ? want + 511 : 0));
        }
    }
    // After a break the old sound is gone.
    c.mOutputTime.mSampleTime = 160 * 512 + 1024;
    CHECK((*d)->DoIOOperation(d, mic, out, 1, kAudioServerPlugInIOOperationWriteMix, 512, &c, speak, NULL) == noErr);
    c.mInputTime.mSampleTime = 155 * 512 + 1024;
    CHECK((*d)->DoIOOperation(d, mic, in, 1, kAudioServerPlugInIOOperationReadInput, 512, &c, hear, NULL) == noErr);
    CHECK(hear[0] == 0 && hear[511] == 0);
    CHECK((*d)->StopIO(d, mic, 1) == noErr && (*d)->StopIO(d, mic, 2) == noErr);
    CHECK(number(mic, kAudioDevicePropertyDeviceIsRunning, G) == 0);
    printf("All good\n");
    return 0;
}
