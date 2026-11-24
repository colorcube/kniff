// kniff-video: video tools for Dolphin's context menu (see qt-shell/common/ToolMain.cpp for the
// shared command line). Needs the system ffmpeg.
#include "Kniff.h"
#include "PresetForm.h"
#include "ToolApi.h"

int main(int argc, char *argv[])
{
    kniff::ToolApi api;
    api.domain = "video";
    api.executable = QStringLiteral("kniff-video");
    api.desktopEntry = QStringLiteral("de.colorcube.kniff.video");
    api.icon = QStringLiteral("de.colorcube.kniff.video");
    api.fallbackIcon = QStringLiteral("video-x-generic");
    api.title = N_("Video tools");
    api.description = N_("Compress and convert videos, remove or extract audio.");
    api.filesHelp = N_("Videos to process.");
    api.noFilesText = N_("No videos selected.");
    api.singleMenu = N_("One “Video tools” submenu");
    api.presetsJson = &kniff_video_presets_json;
    api.defaultPresetsJson = &kniff_video_default_presets_json;
    api.groupsJson = &kniff_video_groups_json;
    api.savePresetsJson = &kniff_video_save_presets_json;
    api.resetPresets = &kniff_video_reset_presets;
    api.refreshServiceMenu = &kniff_video_refresh_servicemenu;
    api.jobStart = &kniff_video_job_start;
    api.makeForm = [](kniff::PresetFormBase::Mode mode, const QJsonArray &groups, QWidget *parent) -> kniff::PresetFormBase * {
        return new VideoPresetForm(mode, groups, parent);
    };
    api.checkReady = []() -> QString {
        return kniff_video_ffmpeg_available() ? QString() : TR("ffmpeg is not installed. Please install the ffmpeg package.");
    };
    return kniff::runTool(argc, argv, api);
}
