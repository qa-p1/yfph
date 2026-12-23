cmake_minimum_required(VERSION 3.20)
project(yfph_vcam10 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

# Build both 64-bit (`-A x64`) and 32-bit (`-A Win32`) DLLs for Windows 10 DirectShow compatibility.
add_library(yfph_vcam10 SHARED
    softcam_filter.cpp
    vcam10.def
)

target_compile_definitions(yfph_vcam10 PRIVATE UNICODE _UNICODE WIN32_LEAN_AND_MEAN)
target_link_libraries(yfph_vcam10 PRIVATE ole32 oleaut32 strmiids uuid advapi32)
