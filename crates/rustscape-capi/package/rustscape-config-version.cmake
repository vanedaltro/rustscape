# Before 1.0, a release fits if it differs only in its last number.
set(PACKAGE_VERSION "@VERSION@")

if(NOT CMAKE_SIZEOF_VOID_P STREQUAL "" AND NOT CMAKE_SIZEOF_VOID_P EQUAL @POINTER@)
  set(PACKAGE_VERSION_UNSUITABLE TRUE)
endif()

string(REGEX MATCH "^([0-9]+)\\.([0-9]+)" _rustscape_own "${PACKAGE_VERSION}")
set(_rustscape_major "${CMAKE_MATCH_1}")
set(_rustscape_minor "${CMAKE_MATCH_2}")
set(PACKAGE_VERSION_COMPATIBLE FALSE)
if(PACKAGE_FIND_VERSION VERSION_EQUAL PACKAGE_VERSION)
  set(PACKAGE_VERSION_EXACT TRUE)
  set(PACKAGE_VERSION_COMPATIBLE TRUE)
elseif(PACKAGE_FIND_VERSION VERSION_LESS PACKAGE_VERSION
       AND PACKAGE_FIND_VERSION_MAJOR EQUAL _rustscape_major)
  if(NOT _rustscape_major EQUAL 0
     OR PACKAGE_FIND_VERSION_COUNT EQUAL 1
     OR PACKAGE_FIND_VERSION_MINOR EQUAL _rustscape_minor)
    set(PACKAGE_VERSION_COMPATIBLE TRUE)
  endif()
endif()
unset(_rustscape_own)
unset(_rustscape_major)
unset(_rustscape_minor)
