# Included after every project() call of the speech engine build (CMAKE_PROJECT_INCLUDE, set in
# .cargo/config.toml). The Vulkan backend builds its shader generator as a nested CMake project in
# <build>/ggml/src/ggml-vulkan/vulkan-shaders-gen-prefix/src/vulkan-shaders-gen-build. Under a
# normal checkout path the compiler checks in that folder pass 260 characters, and MSBuild's file
# tracking cannot create its logs there. This moves that one build folder to <build>/vsg.
include_guard(GLOBAL)
include(ExternalProject)

function(ExternalProject_Add name)
  if(name STREQUAL "vulkan-shaders-gen" AND NOT "BINARY_DIR" IN_LIST ARGN)
    _ExternalProject_Add(${name} BINARY_DIR "${CMAKE_BINARY_DIR}/vsg" ${ARGN})
  else()
    _ExternalProject_Add(${name} ${ARGN})
  endif()
endfunction()
