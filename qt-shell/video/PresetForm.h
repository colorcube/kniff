// Video-specific part of the preset editor (mode, quality/target size, resolution, codec, audio).
#pragma once

#include "PresetFormBase.h"

class QCheckBox;
class QComboBox;
class QDoubleSpinBox;
class QLabel;

class VideoPresetForm : public kniff::PresetFormBase
{
    Q_OBJECT
public:
    VideoPresetForm(Mode mode, const QJsonArray &groups, QWidget *parent = nullptr);

protected:
    void loadParams(const QJsonObject &params) override;
    QJsonObject storeParams(QJsonObject params) const override;
    void updateEnabled() override;

private:
    QComboBox *m_mode;
    QComboBox *m_level;
    QLabel *m_levelLabel;
    QDoubleSpinBox *m_megabytes;
    QLabel *m_megabytesLabel;
    QComboBox *m_maxSize;
    QComboBox *m_maxFps;
    QComboBox *m_codec;
    QComboBox *m_speed;
    QComboBox *m_audio;
    QCheckBox *m_removeAudio;
};
