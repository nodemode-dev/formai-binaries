cmake_minimum_required(VERSION 3.20)
project(vectorimport C CXX)

foreach(name LIBCDR LIBREVENGE LCMS2 ZLIB BOOST)
  if(NOT ${name}_SOURCE OR NOT ${name}_VERSION)
    message(FATAL_ERROR "set ${name}_SOURCE and ${name}_VERSION; build/vectorimport.sh does")
  endif()
endforeach()
if(NOT VECTORIMPORT_VERSION)
  message(FATAL_ERROR "set VECTORIMPORT_VERSION; build/vectorimport.sh does")
endif()

set(CMAKE_CXX_STANDARD 11)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)
set(CMAKE_POSITION_INDEPENDENT_CODE ON)
set(CMAKE_C_VISIBILITY_PRESET hidden)
set(CMAKE_CXX_VISIBILITY_PRESET hidden)
set(CMAKE_VISIBILITY_INLINES_HIDDEN OFF)
set(CMAKE_SKIP_BUILD_RPATH OFF)
set(CMAKE_BUILD_WITH_INSTALL_RPATH ON)

if(WIN32)
  set(LIBRARY_KIND STATIC)
else()
  set(LIBRARY_KIND SHARED)
endif()

if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
  add_compile_options(-fstack-protector-strong -fstack-clash-protection)
  add_compile_definitions($<$<CONFIG:Release>:_FORTIFY_SOURCE=2>)
  add_link_options(-Wl,-z,relro,-z,now,-z,noexecstack -Wl,--as-needed)
  set(CMAKE_INSTALL_RPATH "$ORIGIN")
elseif(APPLE)
  add_compile_options(-fstack-protector-strong)
  set(CMAKE_INSTALL_NAME_DIR "@rpath")
  set(CMAKE_BUILD_WITH_INSTALL_NAME_DIR ON)
  set(CMAKE_INSTALL_RPATH "@loader_path")
endif()

file(GLOB ZLIB_C ${ZLIB_SOURCE}/*.c)
add_library(z STATIC ${ZLIB_C})
target_include_directories(z PUBLIC ${ZLIB_SOURCE})
if(NOT WIN32)
  target_compile_definitions(z PRIVATE HAVE_UNISTD_H HAVE_HIDDEN)
endif()

file(GLOB LCMS2_C ${LCMS2_SOURCE}/src/*.c)
add_library(lcms2 STATIC ${LCMS2_C})
target_include_directories(lcms2 PUBLIC ${LCMS2_SOURCE}/include PRIVATE ${LCMS2_SOURCE}/src)
if(NOT WIN32)
  find_package(Threads REQUIRED)
  target_link_libraries(lcms2 PRIVATE Threads::Threads m)
endif()

set(REVENGE ${LIBREVENGE_SOURCE}/src/lib)
add_library(revenge ${LIBRARY_KIND}
  ${REVENGE}/RVNGBinaryData.cpp ${REVENGE}/RVNGMemoryStream.cpp ${REVENGE}/RVNGProperty.cpp
  ${REVENGE}/RVNGPropertyList.cpp ${REVENGE}/RVNGPropertyListVector.cpp ${REVENGE}/RVNGString.cpp
  ${REVENGE}/RVNGStringVector.cpp ${REVENGE}/RVNGSVGDrawingGenerator.cpp)
target_include_directories(revenge PUBLIC ${LIBREVENGE_SOURCE}/inc)
target_include_directories(revenge SYSTEM PRIVATE ${BOOST_SOURCE})
target_compile_definitions(revenge PRIVATE LIBREVENGE_BUILD BOOST_ERROR_CODE_HEADER_ONLY)
set_target_properties(revenge PROPERTIES OUTPUT_NAME revenge-0.0 SOVERSION 0)

add_library(revenge_stream ${LIBRARY_KIND}
  ${REVENGE}/RVNGStreamImplementation.cpp ${REVENGE}/RVNGDirectoryStream.cpp
  ${REVENGE}/RVNGOLEStream.cpp ${REVENGE}/RVNGZipStream.cpp)
target_include_directories(revenge_stream PUBLIC ${LIBREVENGE_SOURCE}/inc)
target_include_directories(revenge_stream SYSTEM PRIVATE ${BOOST_SOURCE})
target_compile_definitions(revenge_stream PRIVATE LIBREVENGE_STREAM_BUILD)
target_link_libraries(revenge_stream PRIVATE z PUBLIC revenge)
set_target_properties(revenge_stream PROPERTIES OUTPUT_NAME revenge-stream-0.0 SOVERSION 0)

set(CDR ${LIBCDR_SOURCE}/src/lib)
add_library(cdr ${LIBRARY_KIND}
  ${CDR}/CDRDocument.cpp ${CDR}/CMXDocument.cpp ${CDR}/CDRCollector.cpp ${CDR}/CDRContentCollector.cpp
  ${CDR}/CDRInternalStream.cpp ${CDR}/CDROutputElementList.cpp ${CDR}/CDRParser.cpp ${CDR}/CDRPath.cpp
  ${CDR}/CDRStylesCollector.cpp ${CDR}/CDRTransforms.cpp ${CDR}/CDRTypes.cpp ${CDR}/CMXParser.cpp
  ${CDR}/CommonParser.cpp ${CDR}/libcdr_utils.cpp)
target_include_directories(cdr PUBLIC ${LIBCDR_SOURCE}/inc)
target_include_directories(cdr SYSTEM PRIVATE ${BOOST_SOURCE})
target_compile_definitions(cdr PRIVATE LIBCDR_BUILD=1 BOOST_ERROR_CODE_HEADER_ONLY BOOST_SYSTEM_NO_DEPRECATED)
target_link_libraries(cdr PRIVATE lcms2 z revenge_stream PUBLIC revenge)
if(APPLE)
  target_link_libraries(cdr PRIVATE iconv)
endif()
set_target_properties(cdr PROPERTIES OUTPUT_NAME cdr-0.1 SOVERSION 1)

if(NOT WIN32)
  target_compile_definitions(revenge PRIVATE LIBREVENGE_VISIBILITY)
  target_compile_definitions(revenge_stream PRIVATE LIBREVENGE_STREAM_VISIBILITY)
  target_compile_definitions(cdr PRIVATE LIBCDR_VISIBILITY)
endif()

add_executable(vectorimport src/main.cpp src/painter.cpp src/text.cpp src/files.cpp src/confine.cpp)
target_compile_definitions(vectorimport PRIVATE
  VECTORIMPORT_VERSION="${VECTORIMPORT_VERSION}" LIBCDR_VERSION="${LIBCDR_VERSION}"
  LIBREVENGE_VERSION="${LIBREVENGE_VERSION}" LCMS2_VERSION="${LCMS2_VERSION}" ZLIB_VERSION_BUILT="${ZLIB_VERSION}")
target_compile_options(vectorimport PRIVATE -Wall -Wextra)
target_link_libraries(vectorimport PRIVATE cdr revenge_stream revenge)
if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
  set_target_properties(vectorimport PROPERTIES INSTALL_RPATH "$ORIGIN/lib")
elseif(APPLE)
  target_link_libraries(vectorimport PRIVATE iconv)
  set_target_properties(vectorimport PROPERTIES INSTALL_RPATH "@executable_path/lib")
elseif(WIN32)
  target_link_options(vectorimport PRIVATE -static)
  target_link_libraries(vectorimport PRIVATE shell32)
endif()
