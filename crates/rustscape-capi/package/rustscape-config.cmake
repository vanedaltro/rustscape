# Targets of rustscape:
#
#   rustscape::c           the C interface, as a shared library
#   rustscape::cpp         the C++ interface, with the shared library
#   rustscape::c_static    the same two with the static library
#   rustscape::cpp_static

if(TARGET rustscape::c)
  return()
endif()

get_filename_component(_rustscape_prefix "${CMAKE_CURRENT_LIST_DIR}/../../.." ABSOLUTE)
set(_rustscape_lib "${_rustscape_prefix}/lib")

add_library(rustscape::c SHARED IMPORTED)
set_target_properties(rustscape::c PROPERTIES
  INTERFACE_INCLUDE_DIRECTORIES "${_rustscape_prefix}/include")
if(WIN32)
  set_target_properties(rustscape::c PROPERTIES
    IMPORTED_LOCATION "${_rustscape_prefix}/bin/@SHARED@"
    IMPORTED_IMPLIB "${_rustscape_lib}/@IMPORT@")
elseif(APPLE)
  set_target_properties(rustscape::c PROPERTIES
    IMPORTED_LOCATION "${_rustscape_lib}/@SHARED@"
    IMPORTED_SONAME "@rpath/@SHARED@")
else()
  set_target_properties(rustscape::c PROPERTIES
    IMPORTED_LOCATION "${_rustscape_lib}/@SHARED@"
    IMPORTED_SONAME "@SHARED@")
endif()

add_library(rustscape::c_static STATIC IMPORTED)
set_target_properties(rustscape::c_static PROPERTIES
  INTERFACE_INCLUDE_DIRECTORIES "${_rustscape_prefix}/include"
  IMPORTED_LINK_INTERFACE_LANGUAGES "C"
  IMPORTED_LOCATION "${_rustscape_lib}/@STATIC@"
  INTERFACE_LINK_LIBRARIES "@SYSTEM_LIST@"
  INTERFACE_LINK_OPTIONS "@SYSTEM_OPTIONS@")

foreach(_rustscape_kind "" "_static")
  add_library(rustscape::cpp${_rustscape_kind} INTERFACE IMPORTED)
  set_target_properties(rustscape::cpp${_rustscape_kind} PROPERTIES
    INTERFACE_COMPILE_FEATURES cxx_std_17
    INTERFACE_LINK_LIBRARIES rustscape::c${_rustscape_kind})
endforeach()

set(rustscape_FOUND TRUE)
unset(_rustscape_kind)
unset(_rustscape_lib)
unset(_rustscape_prefix)
