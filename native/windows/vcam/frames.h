// SPDX-License-Identifier: MIT
#pragma once

#include "common.h"

// Reads the pictures that yfph sends over a pipe, and always has one to show.
class Frames {
public:
    Frames() = default;
    ~Frames() { stop(); }
    Frames(const Frames&) = delete;
    Frames& operator=(const Frames&) = delete;

    void start();
    void stop();
    // Draws the newest picture as NV12 of any size, with bars where the shape differs.
    void draw(uint8_t* y, uint8_t* uv, size_t pitch, uint32_t w, uint32_t h);
    // Waits for a picture that was not drawn yet, or until the time is over.
    void wait(DWORD ms) { WaitForSingleObject(fresh_, ms); }

private:
    static DWORD WINAPI run(void* me);
    void read();
    bool take(HANDLE pipe, void* to, size_t n);

    SRWLOCK lock_ = SRWLOCK_INIT;
    std::vector<uint8_t> i420_;
    uint32_t w_ = 0, h_ = 0;
    std::atomic<bool> on_{false};
    HANDLE thread_ = nullptr;
    HANDLE fresh_ = CreateEventW(nullptr, FALSE, FALSE, nullptr);
    HANDLE end_ = CreateEventW(nullptr, TRUE, FALSE, nullptr);
};
