# A project that uses an installed rustscape:
#
#   cmake -S . -B build -DCMAKE_PREFIX_PATH=PREFIX && cmake --build build

cmake_minimum_required(VERSION 3.20)
project(heater LANGUAGES C CXX)

find_package(rustscape 0.0 REQUIRED)

set(CMAKE_RUNTIME_OUTPUT_DIRECTORY "$<1:${CMAKE_BINARY_DIR}>")
add_compile_definitions(MODELS="${CMAKE_CURRENT_SOURCE_DIR}")

add_executable(heater heater.c)
target_link_libraries(heater PRIVATE rustscape::c)
add_executable(heater_static heater.c)
target_link_libraries(heater_static PRIVATE rustscape::c_static)
add_executable(heater_cpp heater.cpp)
target_link_libraries(heater_cpp PRIVATE rustscape::cpp)
if(UNIX AND NOT APPLE)
  target_link_libraries(heater PRIVATE m)
endif()
