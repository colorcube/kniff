// Everything the shared shell (settings dialog, start-up, jobs) needs to know about one tool.
#pragma once

#include <QJsonArray>
#include <QString>
#include <QStringList>
#include <functional>
#include <vector>

#include "PresetFormBase.h"
#include "kniff_ffi.h"

class QWidget;

namespace kniff {

// An extra command-line action of a tool, e.g. kniff-image --show-metadata <files>.
struct ExtraAction {
    QString option;      // "show-metadata"
    const char *help;    // msgid
    std::function<int(const QStringList &files)> run;
};

struct ToolApi {
    // Translation domain and tool id ("image", "video").
    const char *domain;
    QString executable;   // "kniff-image"
    QString desktopEntry; // "de.colorcube.kniff.image"
    QString icon;         // theme icon of the tool
    QString fallbackIcon; // "image-x-generic"
    // msgids
    const char *title;        // "Image tools"
    const char *description;  // command-line help
    const char *filesHelp;    // "Images to process."
    const char *noFilesText;  // "No images selected."
    const char *singleMenu;   // "One “Image tools” submenu"

    // Rust entry points (crates/ffi-<tool>)
    char *(*presetsJson)();
    char *(*defaultPresetsJson)();
    char *(*groupsJson)();
    int32_t (*savePresetsJson)(const char *json, char **error);
    int32_t (*resetPresets)(char **error);
    void (*refreshServiceMenu)();
    KniffJobStartFn jobStart;

    // The tool's preset form.
    std::function<PresetFormBase *(PresetFormBase::Mode, const QJsonArray &groups, QWidget *parent)> makeForm;
    // Checked before a run; returns an error text to show, or an empty string.
    std::function<QString()> checkReady;
    std::vector<ExtraAction> extraActions;
};

// Runs the tool: settings dialog, preset run, custom run or an extra action, depending on the
// command line. Call from main().
int runTool(int argc, char *argv[], const ToolApi &api);

// exec() a dialog. For docs and CI: KNIFF_SCREENSHOT=file.png saves the dialog and closes it.
int execDialog(class QDialog &dlg);

} // namespace kniff
