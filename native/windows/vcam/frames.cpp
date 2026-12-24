// SPDX-License-Identifier: MIT
#include "frames.h"

#include <algorithm>
#include <cstring>

namespace {

constexpr wchar_t PIPE[] = L"\\\\.\\pipe\\yfph-cam";
constexpr uint32_t MARK = 0x48504659;  // "YFPH"

// What comes before each picture. The picture is I420 without gaps.
struct Head {
    uint32_t mark, w, h, bytes;
};

// One plane, resized with a mix of the four nearest points.
void resize(const uint8_t* from, uint32_t fw, uint32_t fh, uint32_t fstep, uint8_t* to,
            uint32_t tw, uint32_t th, size_t pitch, uint32_t step) {
    if (fw == tw && fh == th) {
        for (uint32_t y = 0; y < th; ++y) {
            if (step == 1) {
                std::memcpy(to + y * pitch, from + size_t(y) * fstep, tw);
            } else {
                for (uint32_t x = 0; x < tw; ++x) to[y * pitch + x * step] = from[y * fstep + x];
            }
        }
        return;
    }
    const uint32_t dx = uint32_t((uint64_t(fw) << 16) / tw);
    const uint32_t dy = uint32_t((uint64_t(fh) << 16) / th);
    for (uint32_t y = 0; y < th; ++y) {
        const int64_t at = std::max<int64_t>(0, int64_t(y) * dy + dy / 2 - 0x8000);
        const uint32_t y0 = std::min(uint32_t(at >> 16), fh - 1), y1 = std::min(y0 + 1, fh - 1);
        const uint32_t b = uint32_t(at >> 8) & 255;
        const uint8_t *r0 = from + size_t(y0) * fstep, *r1 = from + size_t(y1) * fstep;
        uint8_t* out = to + y * pitch;
        for (uint32_t x = 0; x < tw; ++x) {
            const int64_t ax = std::max<int64_t>(0, int64_t(x) * dx + dx / 2 - 0x8000);
            const uint32_t x0 = std::min(uint32_t(ax >> 16), fw - 1), x1 = std::min(x0 + 1, fw - 1);
            const uint32_t a = uint32_t(ax >> 8) & 255;
            const uint32_t top = r0[x0] * (256 - a) + r0[x1] * a;
            const uint32_t low = r1[x0] * (256 - a) + r1[x1] * a;
            out[x * step] = uint8_t((top * (256 - b) + low * b + 0x8000) >> 16);
        }
    }
}

void fill(uint8_t* y, uint8_t* uv, size_t pitch, uint32_t w, uint32_t h, uint8_t v) {
    for (uint32_t r = 0; r < h; ++r) std::memset(y + r * pitch, v, w);
    for (uint32_t r = 0; r < h / 2; ++r) std::memset(uv + r * pitch, 128, w);
}

// What is shown while no phone sends: the dot of yfph on a dark ground.
void waiting(uint8_t* y, uint8_t* uv, size_t pitch, uint32_t w, uint32_t h) {
    fill(y, uv, pitch, w, h, 30);
    const int64_t cx = w / 2, cy = h / 2, r = h / 14;
    for (int64_t j = cy - r; j <= cy + r; ++j) {
        for (int64_t i = cx - r; i <= cx + r; ++i) {
            if ((i - cx) * (i - cx) + (j - cy) * (j - cy) > r * r) continue;
            y[j * pitch + i] = 97;
            uint8_t* c = uv + (j / 2) * pitch + (i & ~1);
            c[0] = 198;
            c[1] = 96;
        }
    }
}

}  // namespace

void Frames::start() {
    if (on_.exchange(true)) return;
    ResetEvent(end_);
    thread_ = CreateThread(nullptr, 0, run, this, 0, nullptr);
}

void Frames::stop() {
    if (!on_.exchange(false)) return;
    SetEvent(end_);
    // The thread may sit in a read, which has to be called off.
    while (thread_ && WaitForSingleObject(thread_, 20) == WAIT_TIMEOUT) CancelSynchronousIo(thread_);
    if (thread_) CloseHandle(thread_);
    thread_ = nullptr;
    Lock l(lock_);
    w_ = h_ = 0;
}

DWORD WINAPI Frames::run(void* me) {
    static_cast<Frames*>(me)->read();
    return 0;
}

bool Frames::take(HANDLE pipe, void* to, size_t n) {
    auto* at = static_cast<uint8_t*>(to);
    while (n && on_) {
        DWORD got = 0;
        if (!ReadFile(pipe, at, DWORD(std::min<size_t>(n, 1 << 20)), &got, nullptr) || !got) return false;
        at += got;
        n -= got;
    }
    return on_;
}

void Frames::read() {
    std::vector<uint8_t> next;
    while (on_) {
        HANDLE pipe = CreateFileW(PIPE, GENERIC_READ, 0, nullptr, OPEN_EXISTING,
                                  SECURITY_SQOS_PRESENT | SECURITY_ANONYMOUS, nullptr);
        if (pipe == INVALID_HANDLE_VALUE) {
            // yfph is closed, or no phone sends.
            WaitForSingleObject(end_, 300);
            continue;
        }
        Head head;
        while (take(pipe, &head, sizeof head)) {
            const size_t c = size_t((head.w + 1) / 2) * ((head.h + 1) / 2);
            if (head.mark != MARK || !head.w || !head.h || head.w > 8192 || head.h > 8192 ||
                head.bytes != size_t(head.w) * head.h + 2 * c) {
                break;
            }
            next.resize(head.bytes);
            if (!take(pipe, next.data(), next.size())) break;
            {
                Lock l(lock_);
                i420_.swap(next);
                w_ = head.w;
                h_ = head.h;
            }
            SetEvent(fresh_);
        }
        CloseHandle(pipe);
        Lock l(lock_);
        w_ = h_ = 0;
    }
}

void Frames::draw(uint8_t* y, uint8_t* uv, size_t pitch, uint32_t w, uint32_t h) {
    Lock l(lock_);
    if (!w_) {
        waiting(y, uv, pitch, w, h);
        return;
    }
    // The biggest part that has the shape of the picture. Even numbers keep the colours in place.
    uint32_t tw = w, th = h;
    if (uint64_t(w_) * h > uint64_t(h_) * w) {
        th = uint32_t(uint64_t(w) * h_ / w_);
    } else {
        tw = uint32_t(uint64_t(h) * w_ / h_);
    }
    tw = std::max(2u, tw & ~1u);
    th = std::max(2u, th & ~1u);
    const uint32_t x0 = ((w - tw) / 2) & ~1u, y0 = ((h - th) / 2) & ~1u;
    if (tw != w || th != h) fill(y, uv, pitch, w, h, 16);
    const uint32_t cw = (w_ + 1) / 2, ch = (h_ + 1) / 2;
    const uint8_t* u = i420_.data() + size_t(w_) * h_;
    const uint8_t* v = u + size_t(cw) * ch;
    uint8_t* c = uv + size_t(y0 / 2) * pitch + x0;
    resize(i420_.data(), w_, h_, w_, y + size_t(y0) * pitch + x0, tw, th, pitch, 1);
    resize(u, cw, ch, cw, c, tw / 2, th / 2, pitch, 2);
    resize(v, cw, ch, cw, c + 1, tw / 2, th / 2, pitch, 2);
}
