cmake_minimum_required(VERSION 3.22)
project(kniff VERSION 0.1.0 DESCRIPTION "Small KDE tools for Dolphin's context menu" LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)
set(CMAKE_AUTOMOC ON)

include(GNUInstallDirs)

# Every tool is built and packaged on its own (kniff-image, kniff-pdf, ...).
option(KNIFF_BUILD_IMAGE "Build kniff-image" ON)
option(KNIFF_BUILD_VIDEO "Build kniff-video" ON)
option(KNIFF_BUILD_PDF "Build kniff-pdf" ON)
option(KNIFF_CARGO_OFFLINE "Pass --offline to Cargo (sandboxed builds)" OFF)

find_package(Qt6 6.4 REQUIRED COMPONENTS Core Gui Widgets DBus)

# ---------------------------------------------------------------------------------------------
# Rust: one static library with the C ABI (crates/ffi) plus the headless CLIs
find_program(CARGO_EXECUTABLE cargo REQUIRED)
if(CMAKE_BUILD_TYPE STREQUAL "Debug")
    set(CARGO_PROFILE_ARGS "")
    set(CARGO_TARGET_SUBDIR "debug")
else()
    set(CARGO_PROFILE_ARGS "--release")
    set(CARGO_TARGET_SUBDIR "release")
endif()
set(CARGO_EXTRA_ARGS "")
if(KNIFF_CARGO_OFFLINE)
    list(APPEND CARGO_EXTRA_ARGS "--offline")
endif()

set(KNIFF_CARGO_TARGET_DIR "${CMAKE_BINARY_DIR}/cargo-target")
set(KNIFF_RUST_OUT "${KNIFF_CARGO_TARGET_DIR}/${CARGO_TARGET_SUBDIR}")

file(GLOB_RECURSE KNIFF_RUST_SOURCES CONFIGURE_DEPENDS
    "${CMAKE_CURRENT_SOURCE_DIR}/Cargo.toml"
    "${CMAKE_CURRENT_SOURCE_DIR}/Cargo.lock"
    "${CMAKE_CURRENT_SOURCE_DIR}/crates/*.rs"
    "${CMAKE_CURRENT_SOURCE_DIR}/crates/*.toml"
    "${CMAKE_CURRENT_SOURCE_DIR}/apps/*.rs"
    "${CMAKE_CURRENT_SOURCE_DIR}/apps/*.toml"
    "${CMAKE_CURRENT_SOURCE_DIR}/po/*.po"
)

set(CARGO_PKGS "")
set(CARGO_OUTPUTS "")
if(KNIFF_BUILD_IMAGE)
    list(APPEND CARGO_PKGS -p kniff-ffi-image -p kniff-image-cli)
    list(APPEND CARGO_OUTPUTS "${KNIFF_RUST_OUT}/libkniff_ffi_image.a" "${KNIFF_RUST_OUT}/kniff-image-cli")
endif()
if(KNIFF_BUILD_PDF)
    list(APPEND CARGO_PKGS -p kniff-ffi-pdf -p kniff-pdf-cli)
    list(APPEND CARGO_OUTPUTS "${KNIFF_RUST_OUT}/libkniff_ffi_pdf.a" "${KNIFF_RUST_OUT}/kniff-pdf-cli")
endif()
if(KNIFF_BUILD_VIDEO)
    list(APPEND CARGO_PKGS -p kniff-ffi-video -p kniff-video-cli)
    list(APPEND CARGO_OUTPUTS "${KNIFF_RUST_OUT}/libkniff_ffi_video.a" "${KNIFF_RUST_OUT}/kniff-video-cli")
endif()

add_custom_command(
    OUTPUT ${CARGO_OUTPUTS}
    COMMAND "${CARGO_EXECUTABLE}" build ${CARGO_PKGS} ${CARGO_PROFILE_ARGS} ${CARGO_EXTRA_ARGS} --target-dir "${KNIFF_CARGO_TARGET_DIR}"
    DEPENDS ${KNIFF_RUST_SOURCES}
    WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}"
    COMMENT "Building Rust core (cargo)…"
    USES_TERMINAL
)
add_custom_target(kniff_rust ALL DEPENDS ${CARGO_OUTPUTS})

# ---------------------------------------------------------------------------------------------
# Shared Qt code, linked statically into every tool (no runtime -common package)
add_library(kniff_qt_common STATIC
    qt-shell/common/Kniff.h
    qt-shell/common/ToolApi.h
    qt-shell/common/ToolMain.cpp
    qt-shell/common/JobRunner.h
    qt-shell/common/JobRunner.cpp
    qt-shell/common/BatchSession.h
    qt-shell/common/BatchSession.cpp
    qt-shell/common/PresetFormBase.h
    qt-shell/common/PresetFormBase.cpp
    qt-shell/common/SettingsDialog.h
    qt-shell/common/SettingsDialog.cpp
)
add_dependencies(kniff_qt_common kniff_rust)
target_include_directories(kniff_qt_common PUBLIC
    "${CMAKE_CURRENT_SOURCE_DIR}/crates/ffi-core/include"
    "${CMAKE_CURRENT_SOURCE_DIR}/qt-shell/common"
)
target_compile_options(kniff_qt_common PUBLIC -Wall -Wextra -Wpedantic)
target_compile_definitions(kniff_qt_common PUBLIC KNIFF_VERSION="${PROJECT_VERSION}" QT_NO_KEYWORDS)
target_link_libraries(kniff_qt_common PUBLIC Qt6::Core Qt6::Gui Qt6::Widgets Qt6::DBus)

set(KNIFF_SERVICEMENU_DIR "${CMAKE_INSTALL_DATADIR}/kio/servicemenus")

# ---------------------------------------------------------------------------------------------
# kniff-image
if(KNIFF_BUILD_IMAGE)
    add_executable(kniff-image
        qt-shell/image/main.cpp
        qt-shell/image/PresetForm.h
        qt-shell/image/PresetForm.cpp
        qt-shell/image/MetadataDialog.h
        qt-shell/image/MetadataDialog.cpp
    )
    target_include_directories(kniff-image PRIVATE qt-shell/image)
    target_link_libraries(kniff-image PRIVATE kniff_qt_common "${KNIFF_RUST_OUT}/libkniff_ffi_image.a" dl pthread m)
    target_link_options(kniff-image PRIVATE $<$<CONFIG:Release>:-Wl,--gc-sections -s>)

    # The packaged service menu is generated from the built-in presets by the same code the
    # settings dialog uses for the user's menu.
    set(IMAGE_MENU_DIR "${CMAKE_BINARY_DIR}/servicemenus/image")
    add_custom_command(
        OUTPUT "${IMAGE_MENU_DIR}/.stamp"
        COMMAND "${CMAKE_COMMAND}" -E rm -rf "${IMAGE_MENU_DIR}"
        COMMAND "${KNIFF_RUST_OUT}/kniff-image-cli" servicemenu print --dir "${IMAGE_MENU_DIR}" --exec kniff-image
        COMMAND "${CMAKE_COMMAND}" -E touch "${IMAGE_MENU_DIR}/.stamp"
        DEPENDS "${KNIFF_RUST_OUT}/kniff-image-cli"
        COMMENT "Generating kniff-image service menu…"
    )
    add_custom_target(kniff_image_servicemenu ALL DEPENDS "${IMAGE_MENU_DIR}/.stamp")

    install(TARGETS kniff-image RUNTIME DESTINATION "${CMAKE_INSTALL_BINDIR}" COMPONENT image)
    install(PROGRAMS "${KNIFF_RUST_OUT}/kniff-image-cli" DESTINATION "${CMAKE_INSTALL_BINDIR}" COMPONENT image)
    install(DIRECTORY "${IMAGE_MENU_DIR}/" DESTINATION "${KNIFF_SERVICEMENU_DIR}" COMPONENT image
            FILE_PERMISSIONS OWNER_READ OWNER_WRITE OWNER_EXECUTE GROUP_READ GROUP_EXECUTE WORLD_READ WORLD_EXECUTE
            FILES_MATCHING PATTERN "*.desktop")
    install(FILES resources/de.colorcube.kniff.image.desktop DESTINATION "${CMAKE_INSTALL_DATADIR}/applications" COMPONENT image)
    install(FILES resources/icons/de.colorcube.kniff.image.svg DESTINATION "${CMAKE_INSTALL_DATADIR}/icons/hicolor/scalable/apps" COMPONENT image)
    install(FILES packaging/de.colorcube.kniff.image.metainfo.xml DESTINATION "${CMAKE_INSTALL_DATADIR}/metainfo" COMPONENT image)
endif()

# ---------------------------------------------------------------------------------------------
# kniff-video
if(KNIFF_BUILD_VIDEO)
    add_executable(kniff-video
        qt-shell/video/main.cpp
        qt-shell/video/PresetForm.h
        qt-shell/video/PresetForm.cpp
    )
    target_include_directories(kniff-video PRIVATE qt-shell/video)
    target_link_libraries(kniff-video PRIVATE kniff_qt_common "${KNIFF_RUST_OUT}/libkniff_ffi_video.a" dl pthread m)
    target_link_options(kniff-video PRIVATE $<$<CONFIG:Release>:-Wl,--gc-sections -s>)

    set(VIDEO_MENU_DIR "${CMAKE_BINARY_DIR}/servicemenus/video")
    add_custom_command(
        OUTPUT "${VIDEO_MENU_DIR}/.stamp"
        COMMAND "${CMAKE_COMMAND}" -E rm -rf "${VIDEO_MENU_DIR}"
        COMMAND "${KNIFF_RUST_OUT}/kniff-video-cli" servicemenu print --dir "${VIDEO_MENU_DIR}" --exec kniff-video
        COMMAND "${CMAKE_COMMAND}" -E touch "${VIDEO_MENU_DIR}/.stamp"
        DEPENDS "${KNIFF_RUST_OUT}/kniff-video-cli"
        COMMENT "Generating kniff-video service menu…"
    )
    add_custom_target(kniff_video_servicemenu ALL DEPENDS "${VIDEO_MENU_DIR}/.stamp")

    install(TARGETS kniff-video RUNTIME DESTINATION "${CMAKE_INSTALL_BINDIR}" COMPONENT video)
    install(PROGRAMS "${KNIFF_RUST_OUT}/kniff-video-cli" DESTINATION "${CMAKE_INSTALL_BINDIR}" COMPONENT video)
    install(DIRECTORY "${VIDEO_MENU_DIR}/" DESTINATION "${KNIFF_SERVICEMENU_DIR}" COMPONENT video
            FILE_PERMISSIONS OWNER_READ OWNER_WRITE OWNER_EXECUTE GROUP_READ GROUP_EXECUTE WORLD_READ WORLD_EXECUTE
            FILES_MATCHING PATTERN "*.desktop")
    install(FILES resources/de.colorcube.kniff.video.desktop DESTINATION "${CMAKE_INSTALL_DATADIR}/applications" COMPONENT video)
    install(FILES resources/icons/de.colorcube.kniff.video.svg DESTINATION "${CMAKE_INSTALL_DATADIR}/icons/hicolor/scalable/apps" COMPONENT video)
    install(FILES packaging/de.colorcube.kniff.video.metainfo.xml DESTINATION "${CMAKE_INSTALL_DATADIR}/metainfo" COMPONENT video)
endif()

# ---------------------------------------------------------------------------------------------
# kniff-pdf
if(KNIFF_BUILD_PDF)
    add_executable(kniff-pdf
        qt-shell/pdf/main.cpp
        qt-shell/pdf/PresetForm.h
        qt-shell/pdf/PresetForm.cpp
        qt-shell/pdf/MergeDialog.h
        qt-shell/pdf/MergeDialog.cpp
    )
    target_include_directories(kniff-pdf PRIVATE qt-shell/pdf)
    target_link_libraries(kniff-pdf PRIVATE kniff_qt_common "${KNIFF_RUST_OUT}/libkniff_ffi_pdf.a" dl pthread m)
    target_link_options(kniff-pdf PRIVATE $<$<CONFIG:Release>:-Wl,--gc-sections -s>)

    set(PDF_MENU_DIR "${CMAKE_BINARY_DIR}/servicemenus/pdf")
    add_custom_command(
        OUTPUT "${PDF_MENU_DIR}/.stamp"
        COMMAND "${CMAKE_COMMAND}" -E rm -rf "${PDF_MENU_DIR}"
        COMMAND "${KNIFF_RUST_OUT}/kniff-pdf-cli" servicemenu print --dir "${PDF_MENU_DIR}" --exec kniff-pdf
        COMMAND "${CMAKE_COMMAND}" -E touch "${PDF_MENU_DIR}/.stamp"
        DEPENDS "${KNIFF_RUST_OUT}/kniff-pdf-cli"
        COMMENT "Generating kniff-pdf service menu…"
    )
    add_custom_target(kniff_pdf_servicemenu ALL DEPENDS "${PDF_MENU_DIR}/.stamp")

    install(TARGETS kniff-pdf RUNTIME DESTINATION "${CMAKE_INSTALL_BINDIR}" COMPONENT pdf)
    install(PROGRAMS "${KNIFF_RUST_OUT}/kniff-pdf-cli" DESTINATION "${CMAKE_INSTALL_BINDIR}" COMPONENT pdf)
    install(DIRECTORY "${PDF_MENU_DIR}/" DESTINATION "${KNIFF_SERVICEMENU_DIR}" COMPONENT pdf
            FILE_PERMISSIONS OWNER_READ OWNER_WRITE OWNER_EXECUTE GROUP_READ GROUP_EXECUTE WORLD_READ WORLD_EXECUTE
            FILES_MATCHING PATTERN "*.desktop")
    install(FILES resources/de.colorcube.kniff.pdf.desktop DESTINATION "${CMAKE_INSTALL_DATADIR}/applications" COMPONENT pdf)
    install(FILES resources/icons/de.colorcube.kniff.pdf.svg DESTINATION "${CMAKE_INSTALL_DATADIR}/icons/hicolor/scalable/apps" COMPONENT pdf)
    install(FILES packaging/de.colorcube.kniff.pdf.metainfo.xml DESTINATION "${CMAKE_INSTALL_DATADIR}/metainfo" COMPONENT pdf)
endif()

# ---------------------------------------------------------------------------------------------
# Packaging: one .deb/.rpm per tool (CPack components)
set(CPACK_PACKAGE_NAME "kniff")
set(CPACK_PACKAGE_VENDOR "colorcube")
set(CPACK_PACKAGE_VERSION "${PROJECT_VERSION}")
set(CPACK_PACKAGE_CONTACT "René Fritz <rf@colorcube.de>")
set(CPACK_RESOURCE_FILE_LICENSE "${CMAKE_CURRENT_SOURCE_DIR}/LICENSE")
set(CPACK_PACKAGING_INSTALL_PREFIX "/usr")
set(CPACK_GENERATOR "DEB;RPM")
set(CPACK_COMPONENTS_GROUPING IGNORE)
set(CPACK_STRIP_FILES ON)

set(CPACK_DEB_COMPONENT_INSTALL ON)
set(CPACK_DEBIAN_FILE_NAME DEB-DEFAULT)
set(CPACK_DEBIAN_PACKAGE_SECTION "graphics")
set(CPACK_DEBIAN_PACKAGE_SHLIBDEPS ON)
set(CPACK_DEBIAN_PACKAGE_HOMEPAGE "https://github.com/colorcube/kniff")

set(CPACK_RPM_COMPONENT_INSTALL ON)
set(CPACK_RPM_FILE_NAME RPM-DEFAULT)
set(CPACK_RPM_PACKAGE_LICENSE "GPL-3.0-or-later")
set(CPACK_RPM_PACKAGE_URL "https://github.com/colorcube/kniff")
set(CPACK_RPM_PACKAGE_AUTOREQPROV ON)
list(APPEND CPACK_RPM_EXCLUDE_FROM_AUTO_FILELIST_ADDITION
    "/usr/share/applications" "/usr/share/icons" "/usr/share/icons/hicolor" "/usr/share/icons/hicolor/scalable"
    "/usr/share/icons/hicolor/scalable/apps" "/usr/share/metainfo" "/usr/share/kio" "/usr/share/kio/servicemenus")

if(KNIFF_BUILD_IMAGE)
    set(CPACK_COMPONENT_IMAGE_DISPLAY_NAME "kniff-image")
    set(CPACK_COMPONENT_IMAGE_DESCRIPTION
        "Image tools for Dolphin's context menu\n Resize, compress, convert (JPEG, PNG, WebP, AVIF) and rotate images and remove\n metadata, with presets you can edit. No ImageMagick needed.")
    set(CPACK_DEBIAN_IMAGE_PACKAGE_NAME "kniff-image")
    set(CPACK_DEBIAN_IMAGE_PACKAGE_SECTION "graphics")
    set(CPACK_RPM_IMAGE_PACKAGE_NAME "kniff-image")
    set(CPACK_RPM_IMAGE_PACKAGE_SUMMARY "Image tools for Dolphin's context menu")
    set(CPACK_RPM_IMAGE_PACKAGE_GROUP "Applications/Multimedia")
endif()

if(KNIFF_BUILD_VIDEO)
    set(CPACK_COMPONENT_VIDEO_DISPLAY_NAME "kniff-video")
    set(CPACK_COMPONENT_VIDEO_DESCRIPTION
        "Video tools for Dolphin's context menu\n Compress videos for sharing (by quality or to a file size), convert to MP4,\n remove or extract the audio track, with presets you can edit. Uses ffmpeg.")
    set(CPACK_DEBIAN_VIDEO_PACKAGE_NAME "kniff-video")
    set(CPACK_DEBIAN_VIDEO_PACKAGE_SECTION "video")
    set(CPACK_DEBIAN_VIDEO_PACKAGE_DEPENDS "ffmpeg")
    set(CPACK_RPM_VIDEO_PACKAGE_NAME "kniff-video")
    set(CPACK_RPM_VIDEO_PACKAGE_SUMMARY "Video tools for Dolphin's context menu")
    set(CPACK_RPM_VIDEO_PACKAGE_GROUP "Applications/Multimedia")
    # Fedora: ffmpeg (RPM Fusion) or ffmpeg-free both provide the binaries.
    set(CPACK_RPM_VIDEO_PACKAGE_REQUIRES "/usr/bin/ffmpeg, /usr/bin/ffprobe")
endif()

if(KNIFF_BUILD_PDF)
    set(CPACK_COMPONENT_PDF_DISPLAY_NAME "kniff-pdf")
    set(CPACK_COMPONENT_PDF_DESCRIPTION
        "PDF tools for Dolphin's context menu\n Merge (sorted or in your order), split, extract and rotate pages, compress\n (including scans reduced to a few colours), export pages, images and text.")
    set(CPACK_DEBIAN_PDF_PACKAGE_NAME "kniff-pdf")
    set(CPACK_DEBIAN_PDF_PACKAGE_SECTION "text")
    set(CPACK_RPM_PDF_PACKAGE_NAME "kniff-pdf")
    set(CPACK_RPM_PDF_PACKAGE_SUMMARY "PDF tools for Dolphin's context menu")
    set(CPACK_RPM_PDF_PACKAGE_GROUP "Applications/Publishing")
endif()

include(CPack)
