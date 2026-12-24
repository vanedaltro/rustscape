# The generated cases: ../../cases/single, or another directory below cases
# with `idf.py -DCASES=double`.
if(NOT DEFINED CASES)
    set(CASES single)
endif()
set(boards "${CMAKE_CURRENT_LIST_DIR}/../..")
file(GLOB cases "${boards}/cases/${CASES}/*.c")
if(NOT cases AND NOT CMAKE_BUILD_EARLY_EXPANSION)
    message(FATAL_ERROR "write the cases first: cargo run -p rustscape-codegen-c "
        "--example boards -- boards/cases/${CASES} ${CASES}")
endif()

idf_component_register(
    SRCS main.c "${boards}/common/bench.c" ${cases}
    INCLUDE_DIRS "${boards}/common" "${boards}/cases/${CASES}"
    REQUIRES esp_hw_support esp_system freertos)

# As on the desktop: a product and a sum are not merged.
target_compile_options(${COMPONENT_LIB} PRIVATE -ffp-contract=off)
