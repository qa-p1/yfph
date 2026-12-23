cmake_minimum_required(VERSION 3.20)
project(yfph_vcam LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

add_library(yfph_vcam SHARED
    vcam.cpp
    vcam.def
)

target_compile_definitions(yfph_vcam PRIVATE
    UNICODE
    _UNICODE
    WIN32_LEAN_AND_MEAN
)

target_link_libraries(yfph_vcam PRIVATE
    mfplat
    mfuuid
    mfsensorgroup
    ole32
    advapi32
)
