#include "PresetFormBase.h"

#include <QCheckBox>
#include <QComboBox>
#include <QFormLayout>
#include <QGroupBox>
#include <QLineEdit>
#include <QVBoxLayout>

#include "Kniff.h"

namespace kniff {

PresetFormBase::PresetFormBase(Mode mode, const QJsonArray &groups, const QStringList &iconNames, QWidget *parent)
    : QWidget(parent)
    , m_mode(mode)
{
    m_root = new QVBoxLayout(this);
    m_root->setContentsMargins(0, 0, 0, 0);

    if (mode == Mode::Preset) {
        m_general = new QGroupBox(TR("Preset"), this);
        auto *f = new QFormLayout(m_general);
        m_name = new QLineEdit(m_general);
        // Icon: fitting theme icons, or any icon name typed in.
        m_icon = new QComboBox(m_general);
        m_icon->setEditable(true);
        m_icon->setInsertPolicy(QComboBox::NoInsert);
        for (const QString &n : iconNames)
            m_icon->addItem(QIcon::fromTheme(n), n);
        m_group = new QComboBox(m_general);
        for (const auto &g : groups) {
            const QJsonObject o = g.toObject();
            m_group->addItem(QIcon::fromTheme(o.value(QStringLiteral("icon")).toString()), o.value(QStringLiteral("title")).toString(),
                             o.value(QStringLiteral("id")).toString());
        }
        m_inMenu = new QCheckBox(TR("Show in the context menu"), m_general);
        f->addRow(TR("Name:"), m_name);
        f->addRow(TR("Icon:"), m_icon);
        f->addRow(TR("Group:"), m_group);
        f->addRow(QString(), m_inMenu);
        m_root->addWidget(m_general);
        connect(m_name, &QLineEdit::textEdited, this, &PresetFormBase::emitChanged);
        connect(m_icon, &QComboBox::currentTextChanged, this, &PresetFormBase::emitChanged);
        connect(m_group, &QComboBox::currentIndexChanged, this, &PresetFormBase::emitChanged);
        connect(m_inMenu, &QCheckBox::toggled, this, &PresetFormBase::emitChanged);
    }

    m_content = new QVBoxLayout;
    m_content->setContentsMargins(0, 0, 0, 0);
    m_root->addLayout(m_content);
}

void PresetFormBase::finishLayout()
{
    auto *out = new QGroupBox(TR("Save as"), this);
    auto *fo = new QFormLayout(out);
    m_suffix = new QLineEdit(out);
    m_suffix->setPlaceholderText(QStringLiteral("_small"));
    m_subdir = new QLineEdit(out);
    m_subdir->setPlaceholderText(TR("(same folder)"));
    m_overwrite = new QCheckBox(TR("Overwrite existing files, including the original"), out);
    fo->addRow(TR("Name suffix:"), m_suffix);
    fo->addRow(TR("Subfolder:"), m_subdir);
    fo->addRow(QString(), m_overwrite);
    m_root->addWidget(out);
    m_root->addStretch();
    connect(m_suffix, &QLineEdit::textEdited, this, &PresetFormBase::emitChanged);
    connect(m_subdir, &QLineEdit::textEdited, this, &PresetFormBase::emitChanged);
    connect(m_overwrite, &QCheckBox::toggled, this, &PresetFormBase::emitChanged);
    updateEnabled();
}

void PresetFormBase::setPreset(const QJsonObject &preset)
{
    m_loading = true;
    m_preset = preset;
    if (m_general) {
        const QString name = preset.value(QStringLiteral("name")).toString();
        m_name->setText(preset.value(QStringLiteral("translate_name")).toBool() ? kniff::tr(name.toUtf8().constData()) : name);
        m_icon->setCurrentText(preset.value(QStringLiteral("icon")).toString());
        m_group->setCurrentIndex(std::max(0, m_group->findData(preset.value(QStringLiteral("group")).toString())));
        m_inMenu->setChecked(preset.value(QStringLiteral("in_menu")).toBool(true));
    }
    loadParams(preset.value(QStringLiteral("params")).toObject());
    const QJsonObject o = preset.value(QStringLiteral("output")).toObject();
    m_suffix->setText(o.value(QStringLiteral("suffix")).toString());
    m_subdir->setText(o.value(QStringLiteral("subdir")).toString());
    m_overwrite->setChecked(o.value(QStringLiteral("overwrite")).toBool());
    m_loading = false;
    updateEnabled();
}

QJsonObject PresetFormBase::preset() const
{
    QJsonObject preset = m_preset;
    if (m_general) {
        const QString original = preset.value(QStringLiteral("name")).toString();
        const bool translated = preset.value(QStringLiteral("translate_name")).toBool();
        const QString shown = translated ? kniff::tr(original.toUtf8().constData()) : original;
        if (m_name->text() != shown) {
            // The user renamed a built-in preset: from now on it is plain text.
            preset.insert(QStringLiteral("name"), m_name->text());
            preset.insert(QStringLiteral("translate_name"), false);
        }
        const QString icon = m_icon->currentText().trimmed();
        if (icon.isEmpty())
            preset.remove(QStringLiteral("icon"));
        else
            preset.insert(QStringLiteral("icon"), icon);
        preset.insert(QStringLiteral("group"), m_group->currentData().toString());
        preset.insert(QStringLiteral("in_menu"), m_inMenu->isChecked());
    }
    preset.insert(QStringLiteral("params"), storeParams(preset.value(QStringLiteral("params")).toObject()));
    const QString subdir = m_subdir->text().trimmed();
    preset.insert(QStringLiteral("output"),
                  QJsonObject{{QStringLiteral("suffix"), m_suffix->text()},
                              {QStringLiteral("subdir"), subdir.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(subdir)},
                              {QStringLiteral("overwrite"), m_overwrite->isChecked()}});
    return preset;
}

void PresetFormBase::emitChanged()
{
    updateEnabled();
    if (!m_loading)
        Q_EMIT changed();
}

} // namespace kniff
