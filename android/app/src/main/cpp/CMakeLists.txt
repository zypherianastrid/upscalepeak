cmake_minimum_required(VERSION 3.22.1)
project(upscalepeak_native LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

if(NOT DEFINED NCNN_DIR)
    message(FATAL_ERROR "NCNN_DIR must be provided by Gradle")
endif()

set(ncnn_DIR "${NCNN_DIR}/${ANDROID_ABI}/lib/cmake/ncnn")
find_package(ncnn REQUIRED)

add_library(
    upscalepeak_native
    SHARED
    upscale_jni.cpp
)

find_library(android-lib android)
find_library(log-lib log)

target_link_libraries(
    upscalepeak_native
    PRIVATE
    ncnn
    ${android-lib}
    ${log-lib}
)
