#include "PresetForm.h"

#include <QCheckBox>
#include <QComboBox>
#include <QFormLayout>
#include <QGroupBox>
#include <QHBoxLayout>
#include <QLabel>
#include <QSpinBox>
#include <QVBoxLayout>

#include "Kniff.h"

namespace {
// Values of the serde enums in kniff-image-ops/src/params.rs.
const char *const kResizeModes[] = {"", "long-edge", "percent", "fit", "cover"};
const char *const kTransforms[] = {"", "auto", "rotate90", "rotate180", "rotate270", "flip-horizontal", "flip-vertical"};
const char *const kFormats[] = {"keep", "auto", "jpeg", "png", "webp", "avif"};

template<size_t N>
int indexOf(const char *const (&values)[N], const QString &v)
{
    for (size_t i = 0; i < N; ++i)
        if (v == QLatin1String(values[i]))
            return int(i);
    return 0;
}

QStringList iconNames()
{
    return {QStringLiteral("transform-scale"),
            QStringLiteral("zoom-out"),
            QStringLiteral("document-send"),
            QStringLiteral("view-preview"),
            QStringLiteral("archive-insert"),
            QStringLiteral("globe"),
            QStringLiteral("image-jpeg"),
            QStringLiteral("image-png"),
            QStringLiteral("image-x-generic"),
            QStringLiteral("object-rotate-right"),
            QStringLiteral("object-rotate-left"),
            QStringLiteral("transform-rotate"),
            QStringLiteral("object-flip-horizontal"),
            QStringLiteral("object-flip-vertical"),
            QStringLiteral("rotation-allowed"),
            QStringLiteral("edit-clear-all"),
            QStringLiteral("exifinfo"),
            QStringLiteral("mail-attachment"),
            QStringLiteral("smartphone"),
            QStringLiteral("camera-photo"),
            QStringLiteral("photo"),
            QStringLiteral("document-export")};
}
}

ImagePresetForm::ImagePresetForm(Mode mode, const QJsonArray &groups, QWidget *parent)
    : PresetFormBase(mode, groups, iconNames(), parent)
{
    // Image
    auto *image = new QGroupBox(TR("Image"), this);
    auto *fi = new QFormLayout(image);
    m_resizeMode = new QComboBox(image);
    m_resizeMode->addItems({TR("Unchanged"), TR("Longer side"), TR("Percent"), TR("Fit inside"), TR("Fill and crop")});
    m_size1 = new QSpinBox(image);
    m_size1->setRange(1, 50000);
    m_times = new QLabel(QStringLiteral("×"), image);
    m_size2 = new QSpinBox(image);
    m_size2->setRange(1, 50000);
    auto *sizeRow = new QHBoxLayout;
    sizeRow->addWidget(m_size1);
    sizeRow->addWidget(m_times);
    sizeRow->addWidget(m_size2);
    sizeRow->addStretch();
    m_upscale = new QCheckBox(TR("Enlarge smaller images"), image);
    m_transform = new QComboBox(image);
    m_transform->addItems({TR("Unchanged"), TR("Straighten using Exif orientation"), TR("Rotate 90° clockwise"), TR("Rotate 180°"),
                           TR("Rotate 90° counter-clockwise"), TR("Mirror horizontally"), TR("Mirror vertically")});
    fi->addRow(TR("Size:"), m_resizeMode);
    fi->addRow(QString(), sizeRow);
    fi->addRow(QString(), m_upscale);
    fi->addRow(TR("Rotate:"), m_transform);
    contentLayout()->addWidget(image);

    // File
    auto *file = new QGroupBox(TR("File"), this);
    auto *ff = new QFormLayout(file);
    m_format = new QComboBox(file);
    m_format->addItems({TR("Keep format"), TR("Automatic: JPEG for photos, PNG for graphics and transparency"), QStringLiteral("JPEG"),
                        QStringLiteral("PNG"), QStringLiteral("WebP"), QStringLiteral("AVIF")});
    m_setQuality = new QCheckBox(TR("Quality:"), file);
    m_quality = new QSpinBox(file);
    m_quality->setRange(1, 100);
    m_quality->setValue(85);
    auto *qRow = new QHBoxLayout;
    qRow->addWidget(m_setQuality);
    qRow->addWidget(m_quality);
    qRow->addStretch();
    m_progressive = new QCheckBox(TR("Progressive JPEG"), file);
    m_metadata = new QComboBox(file);
    m_metadata->addItems({TR("Keep"), TR("Remove location (GPS)"), TR("Remove all (Exif, GPS, XMP, comments)")});
    m_keepIcc = new QCheckBox(TR("Keep colour profile"), file);
    m_lossless = new QCheckBox(TR("Lossless only (JPEG and PNG; size, rotation and format stay)"), file);
    ff->addRow(TR("Format:"), m_format);
    ff->addRow(QString(), qRow);
    ff->addRow(QString(), m_progressive);
    ff->addRow(TR("Metadata:"), m_metadata);
    ff->addRow(QString(), m_keepIcc);
    ff->addRow(QString(), m_lossless);
    contentLayout()->addWidget(file);

    for (QComboBox *c : {m_resizeMode, m_transform, m_format, m_metadata})
        connect(c, &QComboBox::currentIndexChanged, this, &ImagePresetForm::emitChanged);
    for (QSpinBox *s : {m_size1, m_size2, m_quality})
        connect(s, &QSpinBox::valueChanged, this, &ImagePresetForm::emitChanged);
    for (QCheckBox *c : {m_upscale, m_setQuality, m_progressive, m_keepIcc, m_lossless})
        connect(c, &QCheckBox::toggled, this, &ImagePresetForm::emitChanged);
    finishLayout();
}

void ImagePresetForm::loadParams(const QJsonObject &p)
{
    const QJsonObject r = p.value(QStringLiteral("resize")).toObject();
    const QString mode = r.value(QStringLiteral("mode")).toString();
    m_resizeMode->setCurrentIndex(indexOf(kResizeModes, mode));
    if (mode == QLatin1String("long-edge"))
        m_size1->setValue(r.value(QStringLiteral("px")).toInt(1280));
    else if (mode == QLatin1String("percent"))
        m_size1->setValue(r.value(QStringLiteral("percent")).toInt(50));
    else if (!mode.isEmpty()) {
        m_size1->setValue(r.value(QStringLiteral("width")).toInt(1200));
        m_size2->setValue(r.value(QStringLiteral("height")).toInt(630));
    } else {
        m_size1->setValue(1280);
        m_size2->setValue(960);
    }
    m_upscale->setChecked(p.value(QStringLiteral("allow_upscale")).toBool());
    m_transform->setCurrentIndex(indexOf(kTransforms, p.value(QStringLiteral("transform")).toString()));
    m_format->setCurrentIndex(indexOf(kFormats, p.value(QStringLiteral("format")).toString(QStringLiteral("keep"))));
    const QJsonValue q = p.value(QStringLiteral("quality"));
    m_setQuality->setChecked(q.isDouble());
    if (q.isDouble())
        m_quality->setValue(q.toInt());
    m_progressive->setChecked(p.value(QStringLiteral("progressive")).toBool());
    m_metadata->setCurrentIndex(p.value(QStringLiteral("strip_metadata")).toBool() ? 2 : p.value(QStringLiteral("remove_gps")).toBool() ? 1 : 0);
    m_lossless->setChecked(p.value(QStringLiteral("lossless")).toBool());
    m_keepIcc->setChecked(p.value(QStringLiteral("keep_icc")).toBool(true));
}

QJsonObject ImagePresetForm::storeParams(QJsonObject p) const
{
    const int rm = m_resizeMode->currentIndex();
    if (rm == 0) {
        p.insert(QStringLiteral("resize"), QJsonValue::Null);
    } else {
        QJsonObject r{{QStringLiteral("mode"), QLatin1String(kResizeModes[rm])}};
        if (rm == 1)
            r.insert(QStringLiteral("px"), m_size1->value());
        else if (rm == 2)
            r.insert(QStringLiteral("percent"), m_size1->value());
        else {
            r.insert(QStringLiteral("width"), m_size1->value());
            r.insert(QStringLiteral("height"), m_size2->value());
        }
        p.insert(QStringLiteral("resize"), r);
    }
    p.insert(QStringLiteral("allow_upscale"), m_upscale->isChecked());
    const int t = m_transform->currentIndex();
    p.insert(QStringLiteral("transform"), t == 0 ? QJsonValue(QJsonValue::Null) : QJsonValue(QLatin1String(kTransforms[t])));
    p.insert(QStringLiteral("format"), QLatin1String(kFormats[m_format->currentIndex()]));
    p.insert(QStringLiteral("quality"), m_setQuality->isChecked() ? QJsonValue(m_quality->value()) : QJsonValue(QJsonValue::Null));
    p.insert(QStringLiteral("progressive"), m_progressive->isChecked());
    p.insert(QStringLiteral("strip_metadata"), m_metadata->currentIndex() == 2);
    p.insert(QStringLiteral("remove_gps"), m_metadata->currentIndex() == 1);
    p.insert(QStringLiteral("lossless"), m_lossless->isChecked());
    p.insert(QStringLiteral("keep_icc"), m_keepIcc->isChecked());
    return p;
}

void ImagePresetForm::updateEnabled()
{
    const int rm = m_resizeMode->currentIndex();
    const bool lossy = !m_lossless->isChecked();
    for (QWidget *w : {static_cast<QWidget *>(m_resizeMode), static_cast<QWidget *>(m_transform), static_cast<QWidget *>(m_format),
                       static_cast<QWidget *>(m_setQuality), static_cast<QWidget *>(m_progressive)})
        w->setEnabled(lossy);
    m_size1->setEnabled(lossy && rm != 0);
    m_size1->setSuffix(rm == 2 ? QStringLiteral(" %") : QStringLiteral(" px"));
    const bool box = rm == 3 || rm == 4;
    m_times->setVisible(box);
    m_size2->setVisible(box);
    m_size2->setSuffix(QStringLiteral(" px"));
    m_size2->setEnabled(lossy);
    m_upscale->setEnabled(lossy && rm != 0);
    m_quality->setEnabled(lossy && m_setQuality->isChecked());
    m_keepIcc->setEnabled(m_metadata->currentIndex() == 2);
}
