cmake_minimum_required(VERSION 3.20)
project(yfph_vcam LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
# Everything inside: apps load this library, and may not have the runtime of Visual C++.
set(CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreaded$<$<CONFIG:Debug>:Debug>")

add_library(yfph_vcam SHARED dll.cpp frames.cpp source.cpp dshow.cpp vcam.def)
add_executable(yfph_vcam_test test.cpp)

foreach(part yfph_vcam yfph_vcam_test)
    target_compile_definitions(${part} PRIVATE UNICODE _UNICODE WIN32_LEAN_AND_MEAN NOMINMAX _WIN32_WINNT=0x0A00)
    target_compile_options(${part} PRIVATE /W4 /permissive- /wd4100)
    target_link_libraries(${part} PRIVATE
        mfplat mfuuid mfsensorgroup strmiids ksuser ole32 oleaut32 advapi32 uuid)
endforeach()
# Older systems have no camera profiles, and have to load the library too.
target_link_libraries(yfph_vcam PRIVATE delayimp)
target_link_options(yfph_vcam PRIVATE /DELAYLOAD:mfsensorgroup.dll)
