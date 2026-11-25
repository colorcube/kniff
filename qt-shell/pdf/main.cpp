// kniff-pdf: PDF tools for Dolphin's context menu (see qt-shell/common/ToolMain.cpp for the
// shared command line). Extra: --merge-dialog <files> (put the files in order, then merge).
#include <QApplication>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QMessageBox>

#include "BatchSession.h"
#include "Kniff.h"
#include "MergeDialog.h"
#include "PresetForm.h"
#include "ToolApi.h"

namespace {
int mergeWithDialog(const QStringList &files)
{
    if (files.size() < 2) {
        QMessageBox::information(nullptr, TR("PDF tools"), TR("Select at least two PDF files to merge."));
        return 1;
    }
    MergeDialog dlg(files);
    if (kniff::execDialog(dlg) != QDialog::Accepted)
        return 0;

    // The "merge" preset (its name suffix), in the order chosen here.
    QJsonObject preset;
    for (const auto &v : kniff::takeJson(kniff_pdf_presets_json()).object().value(QStringLiteral("presets")).toArray())
        if (v.toObject().value(QStringLiteral("params")).toObject().value(QStringLiteral("action")).toObject().value(QStringLiteral("kind")) == QLatin1String("merge"))
            preset = v.toObject();
    if (preset.isEmpty())
        preset = QJsonObject{{QStringLiteral("id"), QStringLiteral("merge")},
                             {QStringLiteral("group"), QStringLiteral("pages")},
                             {QStringLiteral("name"), QStringLiteral("merge")},
                             {QStringLiteral("output"), QJsonObject{{QStringLiteral("suffix"), QStringLiteral("_merged")}}}};
    preset.insert(QStringLiteral("params"),
                  QJsonObject{{QStringLiteral("action"), QJsonObject{{QStringLiteral("kind"), QStringLiteral("merge")}, {QStringLiteral("keep_order"), true}}}});

    kniff::BatchSession session(&kniff_pdf_job_start, TR("Merge PDFs"), QStringLiteral("de.colorcube.kniff.pdf"), QStringLiteral("de.colorcube.kniff.pdf"));
    QObject::connect(&session, &kniff::BatchSession::done, qApp, &QApplication::quit);
    if (!session.run(QJsonDocument(preset).toJson(QJsonDocument::Compact), dlg.files()))
        return 1;
    return QApplication::exec();
}
}

int main(int argc, char *argv[])
{
    kniff::ToolApi api;
    api.domain = "pdf";
    api.executable = QStringLiteral("kniff-pdf");
    api.desktopEntry = QStringLiteral("de.colorcube.kniff.pdf");
    api.icon = QStringLiteral("de.colorcube.kniff.pdf");
    api.fallbackIcon = QStringLiteral("application-pdf");
    api.title = N_("PDF tools");
    api.description = N_("Merge, split, rotate, compress and export PDF files.");
    api.filesHelp = N_("PDF files to process.");
    api.noFilesText = N_("No PDF files selected.");
    api.singleMenu = N_("One “PDF tools” submenu");
    api.presetsJson = &kniff_pdf_presets_json;
    api.defaultPresetsJson = &kniff_pdf_default_presets_json;
    api.groupsJson = &kniff_pdf_groups_json;
    api.savePresetsJson = &kniff_pdf_save_presets_json;
    api.resetPresets = &kniff_pdf_reset_presets;
    api.refreshServiceMenu = &kniff_pdf_refresh_servicemenu;
    api.jobStart = &kniff_pdf_job_start;
    api.makeForm = [](kniff::PresetFormBase::Mode mode, const QJsonArray &groups, QWidget *parent) -> kniff::PresetFormBase * {
        return new PdfPresetForm(mode, groups, parent);
    };
    api.extraActions.push_back({QStringLiteral("merge-dialog"), N_("Put the PDF files in order, then merge them."), &mergeWithDialog});
    return kniff::runTool(argc, argv, api);
}
