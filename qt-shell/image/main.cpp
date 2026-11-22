// kniff-image: GUI entry point.
//
//   kniff-image                          preset editor
//   kniff-image --settings <group> …     preset editor, showing that submenu's presets
//   kniff-image --preset <id> <files>    run a preset (service menu)
//   kniff-image --custom <group> <files> ask for options, then run once
//   kniff-image --show-metadata <files>  show camera, date, location, … (read-only)
#include <QApplication>
#include <QCommandLineParser>
#include <QDialog>
#include <QDialogButtonBox>
#include <QFileInfo>
#include <QIcon>
#include <QJsonArray>
#include <QJsonObject>
#include <QMessageBox>
#include <QPushButton>
#include <QTimer>
#include <QVBoxLayout>

#include "BatchSession.h"
#include "Kniff.h"
#include "MetadataDialog.h"
#include "PresetForm.h"
#include "SettingsDialog.h"

using kniff::trf;

namespace {
const QString kDesktopEntry = QStringLiteral("de.colorcube.kniff.image");
const QString kIcon = QStringLiteral("de.colorcube.kniff.image");

QJsonObject findPreset(const QJsonArray &presets, const QString &id)
{
    for (const auto &v : presets)
        if (v.toObject().value(QStringLiteral("id")).toString() == id)
            return v.toObject();
    return {};
}

QJsonObject firstOfGroup(const QJsonArray &presets, const QString &group)
{
    for (const auto &v : presets)
        if (v.toObject().value(QStringLiteral("group")).toString() == group)
            return v.toObject();
    return {};
}

QString groupTitle(const QString &group)
{
    for (const auto &g : kniff::takeJson(kniff_image_groups_json()).array())
        if (g.toObject().value(QStringLiteral("id")).toString() == group)
            return g.toObject().value(QStringLiteral("title")).toString();
    return T("Image tools");
}

// exec() a dialog. For docs and CI: KNIFF_SCREENSHOT=file.png saves the dialog and closes it.
int execDialog(QDialog &dlg)
{
    const QString shot = qEnvironmentVariable("KNIFF_SCREENSHOT");
    if (!shot.isEmpty())
        QTimer::singleShot(500, &dlg, [&dlg, shot] {
            dlg.grab().save(shot);
            dlg.reject();
        });
    return dlg.exec();
}

// Dialog for a one-off run; returns an empty object if cancelled.
QJsonObject askCustom(const QString &group, const QJsonArray &presets, int fileCount)
{
    QJsonObject base = firstOfGroup(presets, group);
    if (base.isEmpty())
        base = QJsonObject{{QStringLiteral("params"), QJsonObject{}}, {QStringLiteral("output"), QJsonObject{}}};
    base.insert(QStringLiteral("id"), QStringLiteral("custom"));
    base.insert(QStringLiteral("group"), group);
    base.insert(QStringLiteral("name"), QStringLiteral("custom"));

    QDialog dlg;
    dlg.setWindowTitle(groupTitle(group));
    auto *lay = new QVBoxLayout(&dlg);
    auto *form = new PresetForm(PresetForm::Mode::Custom, {}, &dlg);
    form->setPreset(base);
    auto *buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel, &dlg);
    buttons->button(QDialogButtonBox::Ok)->setText(trf("Process {0} files", QString::number(fileCount)));
    buttons->button(QDialogButtonBox::Cancel)->setText(T("Cancel"));
    QObject::connect(buttons, &QDialogButtonBox::accepted, &dlg, &QDialog::accept);
    QObject::connect(buttons, &QDialogButtonBox::rejected, &dlg, &QDialog::reject);
    lay->addWidget(form);
    lay->addWidget(buttons);
    if (dlg.exec() != QDialog::Accepted)
        return {};
    return form->preset();
}
}

int main(int argc, char *argv[])
{
    QApplication app(argc, argv);
    QApplication::setApplicationName(QStringLiteral("kniff-image"));
    QApplication::setApplicationVersion(QStringLiteral(KNIFF_VERSION));
    QApplication::setOrganizationDomain(QStringLiteral("colorcube.de"));
    QGuiApplication::setDesktopFileName(kDesktopEntry);
    QApplication::setWindowIcon(QIcon::fromTheme(kIcon, QIcon::fromTheme(QStringLiteral("image-x-generic"))));
    QApplication::setQuitOnLastWindowClosed(false);
    kniff::domain() = "image";

    // After a package update, regenerate the user's service menu if it is outdated.
    kniff_image_refresh_servicemenu();

    QCommandLineParser parser;
    parser.setApplicationDescription(T("Resize, compress, convert and rotate images, remove metadata."));
    parser.addHelpOption();
    parser.addVersionOption();
    const QCommandLineOption presetOpt(QStringLiteral("preset"), T("Run the preset with this id."), QStringLiteral("id"));
    const QCommandLineOption customOpt(QStringLiteral("custom"), T("Ask for the options of this submenu, then run."), QStringLiteral("group"));
    const QCommandLineOption settingsOpt(QStringLiteral("settings"), T("Open the preset editor at this submenu."), QStringLiteral("group"));
    const QCommandLineOption metadataOpt(QStringLiteral("show-metadata"), T("Show the metadata of the images."));
    parser.addOptions({presetOpt, customOpt, settingsOpt, metadataOpt});
    parser.addPositionalArgument(QStringLiteral("files"), T("Images to process."), QStringLiteral("[files…]"));
    parser.process(app);

    QStringList files;
    for (const QString &f : parser.positionalArguments())
        files << QFileInfo(f).absoluteFilePath();

    if (parser.isSet(metadataOpt)) {
        if (files.isEmpty()) {
            QMessageBox::information(nullptr, T("Image tools"), T("No images selected."));
            return 1;
        }
        MetadataDialog dlg(files);
        execDialog(dlg);
        return 0;
    }

    const bool runPreset = parser.isSet(presetOpt);
    const bool runCustom = parser.isSet(customOpt);

    if (!(runPreset || runCustom) || files.isEmpty()) {
        if (runPreset || runCustom) {
            QMessageBox::information(nullptr, T("Image tools"), T("No images selected."));
            return 1;
        }
        SettingsDialog dlg(parser.value(settingsOpt));
        execDialog(dlg);
        return 0;
    }

    const QJsonArray presets = kniff::takeJson(kniff_image_presets_json()).object().value(QStringLiteral("presets")).toArray();
    QJsonObject preset;
    QString title;
    if (runPreset) {
        preset = findPreset(presets, parser.value(presetOpt));
        if (preset.isEmpty()) {
            QMessageBox::warning(nullptr, T("Image tools"),
                                 trf("The preset “{0}” no longer exists. Open the settings to update the context menu.", parser.value(presetOpt)));
            return 1;
        }
        title = groupTitle(preset.value(QStringLiteral("group")).toString());
    } else {
        preset = askCustom(parser.value(customOpt), presets, int(files.size()));
        if (preset.isEmpty())
            return 0;
        title = groupTitle(parser.value(customOpt));
    }

    kniff::BatchSession session(&kniff_image_job_start, title, kDesktopEntry, kIcon);
    QObject::connect(&session, &kniff::BatchSession::done, &app, &QApplication::quit);
    if (!session.run(QJsonDocument(preset).toJson(QJsonDocument::Compact), files)) {
        QMessageBox::warning(nullptr, title, T("The preset is invalid."));
        return 1;
    }
    return QApplication::exec();
}
