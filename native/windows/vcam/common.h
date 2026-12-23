// SPDX-License-Identifier: MIT
// What every part of the yfph camera shares.
#pragma once

#include <windows.h>
#include <initguid.h>
#include <atomic>
#include <cstdint>
#include <vector>

#include <wrl/client.h>

using Microsoft::WRL::ComPtr;

inline constexpr wchar_t CAMERA_NAME[] = L"yfph Camera";

// {8E42B91F-6B2C-4E7A-9F14-7D8E12C4A501}: the camera of Windows 11.
inline constexpr GUID CLASS_SOURCE = {
    0x8e42b91f, 0x6b2c, 0x4e7a, {0x9f, 0x14, 0x7d, 0x8e, 0x12, 0xc4, 0xa5, 0x01}};
// {9F51C20A-7C3D-4F8B-8A25-3E9F21D5B602}: the camera of Windows 10 (DirectShow).
inline constexpr GUID CLASS_FILTER = {
    0x9f51c20a, 0x7c3d, 0x4f8b, {0x8a, 0x25, 0x3e, 0x9f, 0x21, 0xd5, 0xb6, 0x02}};

struct Size {
    uint32_t w, h;
};
// What apps can choose from. The first is what they get when they do not choose.
inline constexpr Size SIZES[] = {{1920, 1080}, {1280, 720}, {960, 540}, {640, 480}, {640, 360}};

// How many objects apps still hold: Windows may take the library away when there are none.
extern std::atomic<long> g_alive;
extern HMODULE g_module;

HRESULT make_source(REFIID iid, void** out);
HRESULT make_filter(REFIID iid, void** out);

// Takes over a new object. (ComPtr::Attach counts once too often in mingw.)
template <class T>
ComPtr<T> own(T* t) {
    ComPtr<T> p;
    *p.GetAddressOf() = t;
    return p;
}

class Lock {
public:
    explicit Lock(SRWLOCK& l) : l_(l) { AcquireSRWLockExclusive(&l_); }
    ~Lock() { ReleaseSRWLockExclusive(&l_); }
    Lock(const Lock&) = delete;
    Lock& operator=(const Lock&) = delete;

private:
    SRWLOCK& l_;
};

// Counts who holds an object.
class Counted {
public:
    Counted() { ++g_alive; }
    virtual ~Counted() { --g_alive; }
    ULONG add() { return ++refs_; }
    ULONG drop() {
        ULONG left = --refs_;
        if (!left) delete this;
        return left;
    }

private:
    std::atomic<ULONG> refs_{1};
};

#define COUNTED                                                  \
    STDMETHODIMP_(ULONG) AddRef() override { return add(); }     \
    STDMETHODIMP_(ULONG) Release() override { return drop(); }
