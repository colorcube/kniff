// Editor for one preset (JSON object as serialised by kniff-core): the shared parts (name, icon,
// group, menu visibility, "Save as") plus a tool-specific middle part supplied by a subclass.
#pragma once

#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>
#include <QWidget>

class QCheckBox;
class QComboBox;
class QGroupBox;
class QLineEdit;
class QVBoxLayout;

namespace kniff {

class PresetFormBase : public QWidget
{
    Q_OBJECT
public:
    enum class Mode {
        Preset, // full editor (settings dialog)
        Custom, // one-off run: no name/icon/group/menu fields
    };

    PresetFormBase(Mode mode, const QJsonArray &groups, const QStringList &iconNames, QWidget *parent = nullptr);

    void setPreset(const QJsonObject &preset);
    QJsonObject preset() const;

Q_SIGNALS:
    void changed();

protected:
    // Subclasses add their group boxes here (between "Preset" and "Save as") in their
    // constructor and must call finishLayout() at its end.
    QVBoxLayout *contentLayout() const { return m_content; }
    void finishLayout();

    // Read/write the tool's "params" object.
    virtual void loadParams(const QJsonObject &params) = 0;
    virtual QJsonObject storeParams(QJsonObject params) const = 0;
    // Enable/disable dependent widgets.
    virtual void updateEnabled() {}

    // Connect a tool widget's change signal to this.
    void emitChanged();
    bool loading() const { return m_loading; }

private:
    Mode m_mode;
    QJsonObject m_preset;
    bool m_loading = false;

    QVBoxLayout *m_root;
    QVBoxLayout *m_content;
    QGroupBox *m_general = nullptr;
    QLineEdit *m_name = nullptr;
    QComboBox *m_icon = nullptr;
    QComboBox *m_group = nullptr;
    QCheckBox *m_inMenu = nullptr;
    QLineEdit *m_suffix = nullptr;
    QLineEdit *m_subdir = nullptr;
    QCheckBox *m_overwrite = nullptr;
};

} // namespace kniff
