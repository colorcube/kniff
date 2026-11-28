// Image-specific part of the preset editor (size, rotation, format, quality, metadata).
#pragma once

#include "PresetFormBase.h"

class QCheckBox;
class QComboBox;
class QLabel;
class QSpinBox;

class ImagePresetForm : public kniff::PresetFormBase
{
    Q_OBJECT
public:
    ImagePresetForm(Mode mode, const QJsonArray &groups, QWidget *parent = nullptr);

protected:
    void loadParams(const QJsonObject &params) override;
    QJsonObject storeParams(QJsonObject params) const override;
    void updateEnabled() override;

private:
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
    QComboBox *m_metadata;
    QCheckBox *m_keepIcc;
    QCheckBox *m_lossless;
};
