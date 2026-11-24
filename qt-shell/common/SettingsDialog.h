// Preset editor: shown when a tool starts without files, or via "Settings…" in the context menu.
#pragma once

#include <QDialog>
#include <QJsonArray>
#include <QJsonObject>

class QCheckBox;
class QComboBox;
class QPushButton;
class QTreeWidget;
class QTreeWidgetItem;

namespace kniff {

class PresetFormBase;
struct ToolApi;

class SettingsDialog : public QDialog
{
    Q_OBJECT
public:
    // `focusGroup`: menu group to select first (e.g. "resize"), may be empty.
    SettingsDialog(const ToolApi &api, const QString &focusGroup, QWidget *parent = nullptr);

    void accept() override;

private:
    void load(const QJsonObject &file);
    void rebuildTree(const QString &selectId);
    void onSelectionChanged();
    void onFormChanged();
    void addPreset();
    void removePreset();
    void movePreset(int delta);
    void restoreDefaults();
    int currentIndex() const;
    QString uniqueId(const QString &base) const;
    QString displayName(const QJsonObject &preset) const;

    const ToolApi &m_api;
    QJsonArray m_groups;
    QJsonArray m_presets;
    QString m_focusGroup;
    bool m_dirty = false;

    QTreeWidget *m_tree;
    PresetFormBase *m_form;
    QPushButton *m_add;
    QPushButton *m_remove;
    QPushButton *m_up;
    QPushButton *m_down;
    QComboBox *m_layout;
    QCheckBox *m_topLevel;
};

} // namespace kniff
