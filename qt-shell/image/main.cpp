// kniff-image: image tools for Dolphin's context menu (see qt-shell/common/ToolMain.cpp for the
// shared command line). Extra: --show-metadata <files>.
#include "Kniff.h"
#include "MetadataDialog.h"
#include "PresetForm.h"
#include "ToolApi.h"

int main(int argc, char *argv[])
{
    kniff::ToolApi api;
    api.domain = "image";
    api.executable = QStringLiteral("kniff-image");
    api.desktopEntry = QStringLiteral("de.colorcube.kniff.image");
    api.icon = QStringLiteral("de.colorcube.kniff.image");
    api.fallbackIcon = QStringLiteral("image-x-generic");
    api.title = N_("Image tools");
    api.description = N_("Resize, compress, convert and rotate images, remove metadata.");
    api.filesHelp = N_("Images to process.");
    api.noFilesText = N_("No images selected.");
    api.singleMenu = N_("One “Image tools” submenu");
    api.presetsJson = &kniff_image_presets_json;
    api.defaultPresetsJson = &kniff_image_default_presets_json;
    api.groupsJson = &kniff_image_groups_json;
    api.savePresetsJson = &kniff_image_save_presets_json;
    api.resetPresets = &kniff_image_reset_presets;
    api.refreshServiceMenu = &kniff_image_refresh_servicemenu;
    api.jobStart = &kniff_image_job_start;
    api.makeForm = [](kniff::PresetFormBase::Mode mode, const QJsonArray &groups, QWidget *parent) -> kniff::PresetFormBase * {
        return new ImagePresetForm(mode, groups, parent);
    };
    api.extraActions.push_back({QStringLiteral("show-metadata"), N_("Show the metadata of the images."), [](const QStringList &files) {
                                    MetadataDialog dlg(files);
                                    kniff::execDialog(dlg);
                                    return 0;
                                }});
    return kniff::runTool(argc, argv, api);
}
