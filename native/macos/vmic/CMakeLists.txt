cmake_minimum_required(VERSION 3.20)
project(yfph_vmic_driver LANGUAGES C)

set(CMAKE_C_STANDARD 11)
set(CMAKE_C_VISIBILITY_PRESET hidden)

add_library(yfph MODULE yfph_audio_driver.c)
set_target_properties(yfph PROPERTIES
    BUNDLE TRUE
    BUNDLE_EXTENSION "driver"
    MACOSX_BUNDLE_INFO_PLIST "${CMAKE_CURRENT_SOURCE_DIR}/Info.plist"
    OUTPUT_NAME "yfph")

add_executable(yfph_vmic_test test.c yfph_audio_driver.c)

foreach(part yfph yfph_vmic_test)
    target_compile_options(${part} PRIVATE -Wall -Wextra -Wno-four-char-constants)
    target_link_libraries(${part} PRIVATE "-framework CoreFoundation" "-framework CoreAudio")
endforeach()
