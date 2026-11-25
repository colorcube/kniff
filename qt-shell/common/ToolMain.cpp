// Shared start-up of every tool:
//
//   kniff-<tool>                          preset editor
//   kniff-<tool> --settings [group] …     preset editor, at that group
//   kniff-<tool> --preset <id> <files>    run a preset (service menu)
//   kniff-<tool> --custom <group> <files> ask for options, then run once
//   kniff-<tool> --<extra action> <files> tool-specific (e.g. --show-metadata)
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
#include <QScrollArea>
#include <QTimer>
#include <QVBoxLayout>

#include "BatchSession.h"
#include "Kniff.h"
#include "SettingsDialog.h"
#include "ToolApi.h"

namespace kniff {

namespace {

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

QString groupTitle(const ToolApi &api, const QString &group)
{
    for (const auto &g : takeJson(api.groupsJson()).array())
        if (g.toObject().value(QStringLiteral("id")).toString() == group)
            return g.toObject().value(QStringLiteral("title")).toString();
    return kniff::tr(api.title);
}

// Dialog for a one-off run; returns an empty object if cancelled.
QJsonObject askCustom(const ToolApi &api, const QString &group, const QJsonArray &presets, int fileCount)
{
    // "--custom <preset id>" starts from that preset, "--custom <group>" from the group's first.
    QJsonObject base = findPreset(presets, group);
    const QString groupId = base.isEmpty() ? group : base.value(QStringLiteral("group")).toString();
    if (base.isEmpty())
        base = firstOfGroup(presets, group);
    if (base.isEmpty())
        base = QJsonObject{{QStringLiteral("params"), QJsonObject{}}, {QStringLiteral("output"), QJsonObject{}}};
    base.insert(QStringLiteral("id"), QStringLiteral("custom"));
    base.insert(QStringLiteral("group"), groupId);
    base.insert(QStringLiteral("name"), QStringLiteral("custom"));

    QDialog dlg;
    dlg.setWindowTitle(groupTitle(api, groupId));
    auto *lay = new QVBoxLayout(&dlg);
    PresetFormBase *form = api.makeForm(PresetFormBase::Mode::Custom, {}, &dlg);
    form->setPreset(base);
    auto *buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel, &dlg);
    buttons->button(QDialogButtonBox::Ok)->setText(TR("Start"));
    Q_UNUSED(fileCount);
    buttons->button(QDialogButtonBox::Cancel)->setText(TR("Cancel"));
    QObject::connect(buttons, &QDialogButtonBox::accepted, &dlg, &QDialog::accept);
    QObject::connect(buttons, &QDialogButtonBox::rejected, &dlg, &QDialog::reject);
    lay->addWidget(form);
    lay->addWidget(buttons);
    if (execDialog(dlg) != QDialog::Accepted)
        return {};
    return form->preset();
}

} // namespace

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

int runTool(int argc, char *argv[], const ToolApi &api)
{
    QApplication app(argc, argv);
    QApplication::setApplicationName(api.executable);
    QApplication::setApplicationVersion(QStringLiteral(KNIFF_VERSION));
    QApplication::setOrganizationDomain(QStringLiteral("colorcube.de"));
    QGuiApplication::setDesktopFileName(api.desktopEntry);
    QApplication::setWindowIcon(QIcon::fromTheme(api.icon, QIcon::fromTheme(api.fallbackIcon)));
    QApplication::setQuitOnLastWindowClosed(false);
    domain() = api.domain;

    // After a package update, regenerate the user's service menu if it is outdated.
    api.refreshServiceMenu();
    const QString title = kniff::tr(api.title);

    QCommandLineParser parser;
    parser.setApplicationDescription(kniff::tr(api.description));
    parser.addHelpOption();
    parser.addVersionOption();
    const QCommandLineOption presetOpt(QStringLiteral("preset"), TR("Run the preset with this id."), QStringLiteral("id"));
    const QCommandLineOption customOpt(QStringLiteral("custom"), TR("Ask for the options of this submenu, then run."), QStringLiteral("group"));
    const QCommandLineOption settingsOpt(QStringLiteral("settings"), TR("Open the preset editor."));
    parser.addOptions({presetOpt, customOpt, settingsOpt});
    std::vector<QCommandLineOption> extraOpts;
    for (const ExtraAction &a : api.extraActions) {
        extraOpts.emplace_back(a.option, kniff::tr(a.help));
        parser.addOption(extraOpts.back());
    }
    parser.addPositionalArgument(QStringLiteral("files"), kniff::tr(api.filesHelp), QStringLiteral("[files…]"));
    parser.process(app);

    // "--settings <group>" from older menus: the group arrives as a positional argument.
    QStringList files;
    for (const QString &f : parser.positionalArguments()) {
        const QFileInfo fi(f);
        if (fi.exists())
            files << fi.absoluteFilePath();
    }
    QString focusGroup;
    if (parser.isSet(settingsOpt) && !parser.positionalArguments().isEmpty() && !QFileInfo::exists(parser.positionalArguments().first()))
        focusGroup = parser.positionalArguments().first();

    for (size_t i = 0; i < api.extraActions.size(); ++i) {
        if (parser.isSet(extraOpts[i])) {
            if (files.isEmpty()) {
                QMessageBox::information(nullptr, title, kniff::tr(api.noFilesText));
                return 1;
            }
            return api.extraActions[i].run(files);
        }
    }

    const bool runPreset = parser.isSet(presetOpt);
    const bool runCustom = parser.isSet(customOpt);
    if (!(runPreset || runCustom)) {
        SettingsDialog dlg(api, focusGroup);
        execDialog(dlg);
        return 0;
    }
    if (files.isEmpty()) {
        QMessageBox::information(nullptr, title, kniff::tr(api.noFilesText));
        return 1;
    }
    if (api.checkReady) {
        const QString problem = api.checkReady();
        if (!problem.isEmpty()) {
            QMessageBox::warning(nullptr, title, problem);
            return 1;
        }
    }

    const QJsonArray presets = takeJson(api.presetsJson()).object().value(QStringLiteral("presets")).toArray();
    QJsonObject preset;
    QString jobTitle;
    if (runPreset) {
        preset = findPreset(presets, parser.value(presetOpt));
        if (preset.isEmpty()) {
            QMessageBox::warning(nullptr, title,
                                 trf("The preset “{0}” no longer exists. Open the settings to update the context menu.", parser.value(presetOpt)));
            return 1;
        }
        jobTitle = groupTitle(api, preset.value(QStringLiteral("group")).toString());
    } else {
        preset = askCustom(api, parser.value(customOpt), presets, int(files.size()));
        if (preset.isEmpty())
            return 0;
        jobTitle = groupTitle(api, preset.value(QStringLiteral("group")).toString());
    }

    BatchSession session(api.jobStart, jobTitle, api.desktopEntry, api.icon);
    QObject::connect(&session, &BatchSession::done, &app, &QApplication::quit);
    if (!session.run(QJsonDocument(preset).toJson(QJsonDocument::Compact), files)) {
        QMessageBox::warning(nullptr, jobTitle, TR("The preset is invalid."));
        return 1;
    }
    return QApplication::exec();
}

} // namespace kniff
