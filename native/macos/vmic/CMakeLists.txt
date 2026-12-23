cmake_minimum_required(VERSION 3.20)
project(yfph_vmic_driver LANGUAGES C)

set(CMAKE_C_STANDARD 11)
set(CMAKE_C_STANDARD_REQUIRED ON)

add_library(yfph MODULE yfph_audio_driver.c)
set_target_properties(yfph PROPERTIES
    BUNDLE TRUE
    BUNDLE_EXTENSION "driver"
    MACOSX_BUNDLE_INFO_PLIST "${CMAKE_CURRENT_SOURCE_DIR}/Info.plist"
    OUTPUT_NAME "yfph"
)

target_link_libraries(yfph PRIVATE
    "-framework CoreFoundation"
    "-framework CoreAudio"
)
