# Tests of the installed C and C++ interface. `cargo xtask c test` runs them.
#
#   cmake -S bindings/c/tests -B BUILD -DCMAKE_PREFIX_PATH=PREFIX

cmake_minimum_required(VERSION 3.20)
project(rustscape_tests LANGUAGES C CXX)

option(SANITIZE "Look for wrong use of memory and undefined behaviour" OFF)
set(EXAMPLES "" CACHE PATH "Programs from the documentation")

find_package(rustscape REQUIRED)
find_package(Threads REQUIRED)

set(CMAKE_C_STANDARD 11)
set(CMAKE_C_EXTENSIONS OFF)
set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_EXTENSIONS OFF)
# One directory also for generators with several configurations.
set(CMAKE_RUNTIME_OUTPUT_DIRECTORY "$<1:${CMAKE_BINARY_DIR}>")

if(MSVC)
  # The functions of C that MSVC warns about are used with care.
  # The others are about parts of C11 that older compilers did not have, functions
  # that only throw, and the constant INFINITY.
  add_compile_options(/W4 /WX /utf-8 /fp:precise /wd4204 /wd4221 /wd4702 /wd4756)
  add_compile_definitions(_CRT_SECURE_NO_WARNINGS)
else()
  add_compile_options(-Wall -Wextra -Wpedantic -Werror -ffp-contract=off)
endif()
if(SANITIZE)
  add_compile_options(-fsanitize=address,undefined -fno-sanitize-recover=all
                      -fno-omit-frame-pointer)
  add_link_options(-fsanitize=address,undefined)
endif()

function(program name library)
  add_executable(${name} ${ARGN})
  target_link_libraries(${name} PRIVATE ${library} Threads::Threads)
  if(NOT MSVC AND library MATCHES "rustscape::c")
    target_link_libraries(${name} PRIVATE m)
  endif()
endfunction()

# Models that several languages use.
get_filename_component(SCENARIO "${CMAKE_CURRENT_SOURCE_DIR}/../../scenario" ABSOLUTE)

enable_testing()
foreach(kind "" "_static")
  program(api${kind} rustscape::c${kind} api.c)
  program(misuse${kind} rustscape::c${kind} misuse.c)
  program(verilog${kind} rustscape::c${kind} verilog.c)
  target_compile_definitions(verilog${kind} PRIVATE SCENARIO="${SCENARIO}")
  program(mixed${kind} rustscape::c${kind} mixed.c)
  target_compile_definitions(mixed${kind} PRIVATE SCENARIO="${SCENARIO}")
  program(assembly${kind} rustscape::c${kind} assembly.c)
  target_compile_definitions(assembly${kind} PRIVATE SCENARIO="${SCENARIO}")
  program(radio${kind} rustscape::c${kind} radio.c)
  program(wrapper${kind} rustscape::cpp${kind} wrapper.cpp second.cpp)
  target_compile_definitions(wrapper${kind} PRIVATE SCENARIO="${SCENARIO}")
  foreach(name api misuse verilog mixed assembly radio wrapper)
    # Each writes files, so each has a directory.
    file(MAKE_DIRECTORY "${CMAKE_BINARY_DIR}/work/${name}${kind}")
    add_test(NAME ${name}${kind} COMMAND ${name}${kind}
             WORKING_DIRECTORY "${CMAKE_BINARY_DIR}/work/${name}${kind}")
    set_tests_properties(${name}${kind} PROPERTIES TIMEOUT 60)
  endforeach()
endforeach()

program(scenario_c rustscape::c scenario.c)
program(scenario_cpp rustscape::cpp scenario.cpp)
foreach(language c cpp)
  add_test(NAME scenario_${language}
           COMMAND scenario_${language} "${SCENARIO}"
                   "${CMAKE_BINARY_DIR}/${language}.txt")
endforeach()

if(EXAMPLES)
  file(GLOB examples "${EXAMPLES}/*.c" "${EXAMPLES}/*.cpp")
  foreach(file ${examples})
    get_filename_component(name "${file}" NAME_WE)
    get_filename_component(kind "${file}" EXT)
    string(REPLACE "." "" kind "${kind}")
    program(${name} rustscape::${kind} "${file}")
  endforeach()
endif()
