#include "SettingsDialog.h"

#include <QCheckBox>
#include <QComboBox>
#include <QDialogButtonBox>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QLabel>
#include <QMessageBox>
#include <QPushButton>
#include <QScrollArea>
#include <QSplitter>
#include <QTreeWidget>
#include <QVBoxLayout>

#include "Kniff.h"
#include "PresetFormBase.h"
#include "ToolApi.h"

namespace kniff {

namespace {
constexpr int kIndexRole = Qt::UserRole + 1; // index into m_presets, -1 for group items
constexpr int kGroupRole = Qt::UserRole + 2;
}

SettingsDialog::SettingsDialog(const ToolApi &api, const QString &focusGroup, QWidget *parent)
    : QDialog(parent)
    , m_api(api)
    , m_groups(takeJson(api.groupsJson()).array())
    , m_focusGroup(focusGroup)
{
    setWindowTitle(trf("{0} – Settings", kniff::tr(api.title)));
    resize(900, 680);

    m_tree = new QTreeWidget(this);
    m_tree->setHeaderHidden(true);
    m_tree->setRootIsDecorated(false);
    m_tree->setMinimumWidth(260);

    m_add = new QPushButton(QIcon::fromTheme(QStringLiteral("list-add")), TR("Add"), this);
    m_remove = new QPushButton(QIcon::fromTheme(QStringLiteral("list-remove")), TR("Remove"), this);
    m_up = new QPushButton(QIcon::fromTheme(QStringLiteral("go-up")), QString(), this);
    m_down = new QPushButton(QIcon::fromTheme(QStringLiteral("go-down")), QString(), this);
    if (m_up->icon().isNull())
        m_up->setText(QStringLiteral("↑"));
    if (m_down->icon().isNull())
        m_down->setText(QStringLiteral("↓"));
    m_up->setToolTip(TR("Move up"));
    m_down->setToolTip(TR("Move down"));
    auto *listButtons = new QHBoxLayout;
    listButtons->addWidget(m_add);
    listButtons->addWidget(m_remove);
    listButtons->addStretch();
    listButtons->addWidget(m_up);
    listButtons->addWidget(m_down);

    auto *left = new QWidget(this);
    auto *leftLay = new QVBoxLayout(left);
    leftLay->setContentsMargins(0, 0, 0, 0);
    leftLay->addWidget(m_tree);
    leftLay->addLayout(listButtons);

    m_form = api.makeForm(PresetFormBase::Mode::Preset, m_groups, this);
    auto *scroll = new QScrollArea(this);
    scroll->setWidget(m_form);
    scroll->setWidgetResizable(true);
    scroll->setFrameShape(QFrame::NoFrame);

    auto *split = new QSplitter(this);
    split->addWidget(left);
    split->addWidget(scroll);
    split->setStretchFactor(1, 1);

    m_layout = new QComboBox(this);
    m_layout->addItem(kniff::tr(api.singleMenu), QStringLiteral("single"));
    m_layout->addItem(TR("One submenu per task"), QStringLiteral("submenus"));
    m_layout->addItem(TR("All entries directly in the context menu"), QStringLiteral("flat"));
    m_layout->setToolTip(TR("Use the last option if the submenus do not appear (Plasma 6.7, KDE bug 524239)."));
    m_topLevel = new QCheckBox(TR("Show at the top level of the context menu (not under “Actions”)"), this);
    auto *menuForm = new QFormLayout;
    menuForm->addRow(TR("Context menu:"), m_layout);
    menuForm->addRow(QString(), m_topLevel);

    auto *buttons = new QDialogButtonBox(QDialogButtonBox::Save | QDialogButtonBox::Cancel | QDialogButtonBox::RestoreDefaults, this);
    buttons->button(QDialogButtonBox::Save)->setText(TR("Save"));
    buttons->button(QDialogButtonBox::Cancel)->setText(TR("Cancel"));
    buttons->button(QDialogButtonBox::RestoreDefaults)->setText(TR("Restore defaults"));

    auto *root = new QVBoxLayout(this);
    root->addWidget(split, 1);
    root->addLayout(menuForm);
    root->addWidget(buttons);

    connect(m_tree, &QTreeWidget::currentItemChanged, this, &SettingsDialog::onSelectionChanged);
    connect(m_form, &PresetFormBase::changed, this, &SettingsDialog::onFormChanged);
    connect(m_add, &QPushButton::clicked, this, &SettingsDialog::addPreset);
    connect(m_remove, &QPushButton::clicked, this, &SettingsDialog::removePreset);
    connect(m_up, &QPushButton::clicked, this, [this] { movePreset(-1); });
    connect(m_down, &QPushButton::clicked, this, [this] { movePreset(+1); });
    connect(m_layout, &QComboBox::currentIndexChanged, this, [this] { m_dirty = true; });
    connect(m_topLevel, &QCheckBox::toggled, this, [this] { m_dirty = true; });
    connect(buttons, &QDialogButtonBox::accepted, this, &SettingsDialog::accept);
    connect(buttons, &QDialogButtonBox::rejected, this, &SettingsDialog::reject);
    connect(buttons->button(QDialogButtonBox::RestoreDefaults), &QPushButton::clicked, this, &SettingsDialog::restoreDefaults);

    load(takeJson(api.presetsJson()).object());
}

void SettingsDialog::load(const QJsonObject &file)
{
    m_presets = file.value(QStringLiteral("presets")).toArray();
    m_layout->setCurrentIndex(std::max(0, m_layout->findData(file.value(QStringLiteral("menu_layout")).toString())));
    m_topLevel->setChecked(file.value(QStringLiteral("top_level")).toBool(true));
    QString select;
    for (const auto &v : std::as_const(m_presets)) {
        const QJsonObject p = v.toObject();
        if (m_focusGroup.isEmpty() || p.value(QStringLiteral("group")).toString() == m_focusGroup) {
            select = p.value(QStringLiteral("id")).toString();
            break;
        }
    }
    rebuildTree(select);
    m_dirty = false;
}

QString SettingsDialog::displayName(const QJsonObject &preset) const
{
    const QString name = preset.value(QStringLiteral("name")).toString();
    return preset.value(QStringLiteral("translate_name")).toBool() ? kniff::tr(name.toUtf8().constData()) : name;
}

void SettingsDialog::rebuildTree(const QString &selectId)
{
    const QSignalBlocker block(m_tree);
    m_tree->clear();
    QTreeWidgetItem *toSelect = nullptr;
    for (const auto &g : std::as_const(m_groups)) {
        const QJsonObject go = g.toObject();
        const QString gid = go.value(QStringLiteral("id")).toString();
        auto *gi = new QTreeWidgetItem(m_tree, {go.value(QStringLiteral("title")).toString()});
        gi->setIcon(0, QIcon::fromTheme(go.value(QStringLiteral("icon")).toString()));
        gi->setData(0, kIndexRole, -1);
        gi->setData(0, kGroupRole, gid);
        gi->setFlags(Qt::ItemIsEnabled | Qt::ItemIsSelectable);
        QFont f = gi->font(0);
        f.setBold(true);
        gi->setFont(0, f);
        for (int i = 0; i < m_presets.size(); ++i) {
            const QJsonObject p = m_presets.at(i).toObject();
            if (p.value(QStringLiteral("group")).toString() != gid)
                continue;
            auto *pi = new QTreeWidgetItem(gi, {displayName(p)});
            pi->setIcon(0, QIcon::fromTheme(p.value(QStringLiteral("icon")).toString(), gi->icon(0)));
            pi->setData(0, kIndexRole, i);
            pi->setData(0, kGroupRole, gid);
            if (!p.value(QStringLiteral("in_menu")).toBool(true))
                pi->setForeground(0, palette().brush(QPalette::Disabled, QPalette::Text));
            if (p.value(QStringLiteral("id")).toString() == selectId)
                toSelect = pi;
        }
    }
    m_tree->expandAll();
    m_tree->setCurrentItem(toSelect ? toSelect : m_tree->topLevelItem(0));
    onSelectionChanged();
}

int SettingsDialog::currentIndex() const
{
    const QTreeWidgetItem *it = m_tree->currentItem();
    return it ? it->data(0, kIndexRole).toInt() : -1;
}

void SettingsDialog::onSelectionChanged()
{
    const int idx = currentIndex();
    m_form->setEnabled(idx >= 0);
    m_remove->setEnabled(idx >= 0);
    m_up->setEnabled(idx >= 0);
    m_down->setEnabled(idx >= 0);
    if (idx >= 0)
        m_form->setPreset(m_presets.at(idx).toObject());
}

void SettingsDialog::onFormChanged()
{
    const int idx = currentIndex();
    if (idx < 0)
        return;
    const QJsonObject before = m_presets.at(idx).toObject();
    const QJsonObject after = m_form->preset();
    m_presets.replace(idx, after);
    m_dirty = true;
    QTreeWidgetItem *it = m_tree->currentItem();
    if (after.value(QStringLiteral("group")) != before.value(QStringLiteral("group"))) {
        rebuildTree(after.value(QStringLiteral("id")).toString());
        return;
    }
    it->setText(0, displayName(after));
    it->setIcon(0, QIcon::fromTheme(after.value(QStringLiteral("icon")).toString(), it->parent() ? it->parent()->icon(0) : QIcon()));
    it->setForeground(0, after.value(QStringLiteral("in_menu")).toBool(true) ? palette().brush(QPalette::Text)
                                                                             : palette().brush(QPalette::Disabled, QPalette::Text));
}

QString SettingsDialog::uniqueId(const QString &base) const
{
    auto taken = [this](const QString &id) {
        for (const auto &v : m_presets)
            if (v.toObject().value(QStringLiteral("id")).toString() == id)
                return true;
        return false;
    };
    for (int n = 1;; ++n) {
        const QString id = QStringLiteral("%1-%2").arg(base).arg(n);
        if (!taken(id))
            return id;
    }
}

void SettingsDialog::addPreset()
{
    const QTreeWidgetItem *it = m_tree->currentItem();
    const QString group = it ? it->data(0, kGroupRole).toString() : m_groups.at(0).toObject().value(QStringLiteral("id")).toString();
    const int idx = currentIndex();
    QJsonObject p = idx >= 0 ? m_presets.at(idx).toObject()
                             : QJsonObject{{QStringLiteral("params"), QJsonObject{}}, {QStringLiteral("output"), QJsonObject{}}};
    p.insert(QStringLiteral("id"), uniqueId(QStringLiteral("my-") + group));
    p.insert(QStringLiteral("group"), group);
    p.insert(QStringLiteral("name"), idx >= 0 ? trf("Copy of {0}", displayName(p)) : TR("New preset"));
    p.insert(QStringLiteral("translate_name"), false);
    p.insert(QStringLiteral("in_menu"), true);
    m_presets.append(p);
    m_dirty = true;
    rebuildTree(p.value(QStringLiteral("id")).toString());
}

void SettingsDialog::removePreset()
{
    const int idx = currentIndex();
    if (idx < 0)
        return;
    m_presets.removeAt(idx);
    m_dirty = true;
    rebuildTree(QString());
}

void SettingsDialog::movePreset(int delta)
{
    const int idx = currentIndex();
    if (idx < 0)
        return;
    const QString group = m_presets.at(idx).toObject().value(QStringLiteral("group")).toString();
    // Swap with the neighbour of the same group.
    for (int j = idx + delta; j >= 0 && j < m_presets.size(); j += delta) {
        if (m_presets.at(j).toObject().value(QStringLiteral("group")).toString() == group) {
            const QJsonValue a = m_presets.at(idx);
            m_presets.replace(idx, m_presets.at(j));
            m_presets.replace(j, a);
            m_dirty = true;
            rebuildTree(a.toObject().value(QStringLiteral("id")).toString());
            return;
        }
    }
}

void SettingsDialog::restoreDefaults()
{
    if (QMessageBox::question(this, windowTitle(), TR("Replace all presets with the built-in defaults?")) != QMessageBox::Yes)
        return;
    char *err = nullptr;
    if (m_api.resetPresets(&err) != 0) {
        QMessageBox::warning(this, windowTitle(), takeString(err));
        return;
    }
    load(takeJson(m_api.defaultPresetsJson()).object());
}

void SettingsDialog::accept()
{
    QJsonObject file{{QStringLiteral("version"), 1},
                     {QStringLiteral("menu_layout"), m_layout->currentData().toString()},
                     {QStringLiteral("top_level"), m_topLevel->isChecked()},
                     {QStringLiteral("presets"), m_presets}};
    char *err = nullptr;
    if (m_api.savePresetsJson(QJsonDocument(file).toJson(QJsonDocument::Compact).constData(), &err) != 0) {
        QMessageBox::warning(this, windowTitle(), trf("The presets could not be saved:\n{0}", takeString(err)));
        return;
    }
    QDialog::accept();
}

} // namespace kniff
