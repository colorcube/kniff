#include "PresetForm.h"

#include <QCheckBox>
#include <QComboBox>
#include <QDoubleSpinBox>
#include <QFormLayout>
#include <QGroupBox>
#include <QLabel>
#include <QVBoxLayout>

#include "Kniff.h"

namespace {
// Values of the serde enums in kniff-video-ops/src/params.rs.
const char *const kModes[] = {"quality", "target-size", "remove-audio", "extract-audio"};
const char *const kLevels[] = {"high", "medium", "small"};
const char *const kCodecs[] = {"h264", "h265", "av1"};
const char *const kSpeeds[] = {"fast", "medium", "slow"};
const int kSizes[] = {0, 2160, 1440, 1080, 720, 480, 360};
const int kFps[] = {0, 60, 30, 25, 24};
const int kAudio[] = {64, 96, 128, 160, 192};

template<typename T, size_t N>
int indexOf(const T (&values)[N], const T &v)
{
    for (size_t i = 0; i < N; ++i)
        if (values[i] == v)
            return int(i);
    return 0;
}

template<size_t N>
int indexOfStr(const char *const (&values)[N], const QString &v)
{
    for (size_t i = 0; i < N; ++i)
        if (v == QLatin1String(values[i]))
            return int(i);
    return 0;
}

QStringList iconNames()
{
    return {QStringLiteral("video-x-generic"),
            QStringLiteral("document-send"),
            QStringLiteral("mail-attachment"),
            QStringLiteral("smartphone"),
            QStringLiteral("video-mp4"),
            QStringLiteral("camera-video"),
            QStringLiteral("document-export"),
            QStringLiteral("archive-insert"),
            QStringLiteral("globe"),
            QStringLiteral("audio-volume-muted"),
            QStringLiteral("audio-x-generic"),
            QStringLiteral("media-playback-start")};
}
}

VideoPresetForm::VideoPresetForm(Mode mode, const QJsonArray &groups, QWidget *parent)
    : PresetFormBase(mode, groups, iconNames(), parent)
{
    auto *box = new QGroupBox(TR("Video"), this);
    auto *f = new QFormLayout(box);
    m_mode = new QComboBox(box);
    m_mode->addItems({TR("Compress to a quality"), TR("Compress to a file size"), TR("Remove audio"), TR("Extract audio")});
    m_level = new QComboBox(box);
    m_level->addItems({TR("High"), TR("Medium"), TR("Small file")});
    m_levelLabel = new QLabel(TR("Quality:"), box);
    m_megabytes = new QDoubleSpinBox(box);
    m_megabytes->setRange(1, 100000);
    m_megabytes->setDecimals(0);
    m_megabytes->setSuffix(QStringLiteral(" MB"));
    m_megabytesLabel = new QLabel(TR("File size:"), box);
    m_maxSize = new QComboBox(box);
    m_maxSize->addItem(TR("Unchanged"));
    for (size_t i = 1; i < std::size(kSizes); ++i)
        m_maxSize->addItem(QStringLiteral("%1p").arg(kSizes[i]));
    m_maxSize->setToolTip(TR("Limit for the shorter side, also for portrait videos. Smaller videos are not enlarged."));
    m_maxFps = new QComboBox(box);
    m_maxFps->addItem(TR("Unchanged"));
    for (size_t i = 1; i < std::size(kFps); ++i)
        m_maxFps->addItem(QStringLiteral("%1 fps").arg(kFps[i]));
    m_codec = new QComboBox(box);
    m_codec->addItems({TR("H.264 (plays everywhere)"), TR("H.265 (smaller, newer devices)"), TR("AV1 (smallest, slow)")});
    m_speed = new QComboBox(box);
    m_speed->addItems({TR("Fast"), TR("Normal"), TR("Slow (smaller file)")});
    f->addRow(TR("Task:"), m_mode);
    f->addRow(m_levelLabel, m_level);
    f->addRow(m_megabytesLabel, m_megabytes);
    f->addRow(TR("Resolution:"), m_maxSize);
    f->addRow(TR("Frame rate:"), m_maxFps);
    f->addRow(TR("Video format:"), m_codec);
    f->addRow(TR("Speed:"), m_speed);
    contentLayout()->addWidget(box);

    auto *audio = new QGroupBox(TR("Audio"), this);
    auto *fa = new QFormLayout(audio);
    m_audio = new QComboBox(audio);
    for (int k : kAudio)
        m_audio->addItem(QStringLiteral("%1 kbit/s").arg(k));
    m_removeAudio = new QCheckBox(TR("Remove audio"), audio);
    fa->addRow(TR("Audio quality:"), m_audio);
    fa->addRow(QString(), m_removeAudio);
    contentLayout()->addWidget(audio);

    for (QComboBox *c : {m_mode, m_level, m_maxSize, m_maxFps, m_codec, m_speed, m_audio})
        connect(c, &QComboBox::currentIndexChanged, this, &VideoPresetForm::emitChanged);
    connect(m_megabytes, &QDoubleSpinBox::valueChanged, this, &VideoPresetForm::emitChanged);
    connect(m_removeAudio, &QCheckBox::toggled, this, &VideoPresetForm::emitChanged);
    finishLayout();
}

void VideoPresetForm::loadParams(const QJsonObject &p)
{
    const QJsonObject mode = p.value(QStringLiteral("mode")).toObject();
    m_mode->setCurrentIndex(indexOfStr(kModes, mode.value(QStringLiteral("kind")).toString(QStringLiteral("quality"))));
    m_level->setCurrentIndex(indexOfStr(kLevels, mode.value(QStringLiteral("level")).toString(QStringLiteral("medium"))));
    m_megabytes->setValue(mode.value(QStringLiteral("megabytes")).toDouble(25));
    m_maxSize->setCurrentIndex(indexOf(kSizes, p.value(QStringLiteral("max_size")).toInt(0)));
    m_maxFps->setCurrentIndex(indexOf(kFps, p.value(QStringLiteral("max_fps")).toInt(0)));
    m_codec->setCurrentIndex(indexOfStr(kCodecs, p.value(QStringLiteral("codec")).toString(QStringLiteral("h264"))));
    m_speed->setCurrentIndex(indexOfStr(kSpeeds, p.value(QStringLiteral("speed")).toString(QStringLiteral("medium"))));
    m_audio->setCurrentIndex(indexOf(kAudio, p.value(QStringLiteral("audio_kbps")).toInt(128)));
    m_removeAudio->setChecked(p.value(QStringLiteral("remove_audio")).toBool());
}

QJsonObject VideoPresetForm::storeParams(QJsonObject p) const
{
    const int m = m_mode->currentIndex();
    QJsonObject mode{{QStringLiteral("kind"), QLatin1String(kModes[m])}};
    if (m == 0)
        mode.insert(QStringLiteral("level"), QLatin1String(kLevels[m_level->currentIndex()]));
    else if (m == 1)
        mode.insert(QStringLiteral("megabytes"), m_megabytes->value());
    p.insert(QStringLiteral("mode"), mode);
    const int size = kSizes[m_maxSize->currentIndex()];
    p.insert(QStringLiteral("max_size"), size ? QJsonValue(size) : QJsonValue(QJsonValue::Null));
    const int fps = kFps[m_maxFps->currentIndex()];
    p.insert(QStringLiteral("max_fps"), fps ? QJsonValue(fps) : QJsonValue(QJsonValue::Null));
    p.insert(QStringLiteral("codec"), QLatin1String(kCodecs[m_codec->currentIndex()]));
    p.insert(QStringLiteral("speed"), QLatin1String(kSpeeds[m_speed->currentIndex()]));
    p.insert(QStringLiteral("audio_kbps"), kAudio[m_audio->currentIndex()]);
    p.insert(QStringLiteral("remove_audio"), m_removeAudio->isChecked());
    return p;
}

void VideoPresetForm::updateEnabled()
{
    const int m = m_mode->currentIndex();
    const bool encode = m == 0 || m == 1;
    m_level->setVisible(m == 0);
    m_levelLabel->setVisible(m == 0);
    m_megabytes->setVisible(m == 1);
    m_megabytesLabel->setVisible(m == 1);
    for (QWidget *w : std::initializer_list<QWidget *>{m_maxSize, m_maxFps, m_codec, m_speed, m_removeAudio})
        w->setEnabled(encode);
    m_audio->setEnabled(encode && !m_removeAudio->isChecked());
}
