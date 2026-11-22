// Edits one image preset (JSON object as serialised by kniff-image-ops).
#pragma once

#include <QJsonArray>
#include <QJsonObject>
#include <QWidget>

class QCheckBox;
class QComboBox;
class QGroupBox;
class QLabel;
class QLineEdit;
class QSpinBox;

class PresetForm : public QWidget
{
    Q_OBJECT
public:
    enum class Mode {
        Preset, // full editor (settings dialog)
        Custom, // one-off run: no name/group/menu fields
    };

    explicit PresetForm(Mode mode, const QJsonArray &groups, QWidget *parent = nullptr);

    void setPreset(const QJsonObject &preset);
    QJsonObject preset() const;

Q_SIGNALS:
    void changed();

private:
    void updateEnabled();
    void emitChanged();

    Mode m_mode;
    QJsonObject m_preset;
    bool m_loading = false;

    QGroupBox *m_general = nullptr;
    QLineEdit *m_name = nullptr;
    QComboBox *m_group = nullptr;
    QCheckBox *m_inMenu = nullptr;
    QComboBox *m_icon = nullptr;

    QComboBox *m_resizeMode;
    QSpinBox *m_size1;
    QLabel *m_times;
    QSpinBox *m_size2;
    QCheckBox *m_upscale;

    QComboBox *m_transform;
    QComboBox *m_format;
    QCheckBox *m_setQuality;
    QSpinBox *m_quality;
    QCheckBox *m_progressive;
    QCheckBox *m_strip;
    QCheckBox *m_keepIcc;

    QLineEdit *m_suffix;
    QLineEdit *m_subdir;
    QCheckBox *m_overwrite;
};
