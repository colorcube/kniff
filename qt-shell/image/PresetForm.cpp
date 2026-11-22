#include "PresetForm.h"

#include <QCheckBox>
#include <QComboBox>
#include <QFormLayout>
#include <QGroupBox>
#include <QHBoxLayout>
#include <QJsonArray>
#include <QLabel>
#include <QLineEdit>
#include <QSpinBox>
#include <QVBoxLayout>

#include "Kniff.h"

namespace {
// Values of the serde enums in kniff-image-ops/src/params.rs.
const char *const kResizeModes[] = {"", "long-edge", "percent", "fit", "cover"};
const char *const kTransforms[] = {"", "auto", "rotate90", "rotate180", "rotate270", "flip-horizontal", "flip-vertical"};
const char *const kFormats[] = {"keep", "jpeg", "png", "webp", "avif"};

template<size_t N>
int indexOf(const char *const (&values)[N], const QString &v)
{
    for (size_t i = 0; i < N; ++i)
        if (v == QLatin1String(values[i]))
            return int(i);
    return 0;
}
}

PresetForm::PresetForm(Mode mode, const QJsonArray &groups, QWidget *parent)
    : QWidget(parent)
    , m_mode(mode)
{
    auto *root = new QVBoxLayout(this);
    root->setContentsMargins(0, 0, 0, 0);

    if (mode == Mode::Preset) {
        m_general = new QGroupBox(T("Preset"), this);
        auto *f = new QFormLayout(m_general);
        m_name = new QLineEdit(m_general);
        m_group = new QComboBox(m_general);
        for (const auto &g : groups) {
            const QJsonObject o = g.toObject();
            m_group->addItem(QIcon::fromTheme(o.value(QStringLiteral("icon")).toString()), o.value(QStringLiteral("title")).toString(),
                             o.value(QStringLiteral("id")).toString());
        }
        m_inMenu = new QCheckBox(T("Show in the context menu"), m_general);
        // Icon: a few fitting theme icons, or any icon name typed in.
        m_icon = new QComboBox(m_general);
        m_icon->setEditable(true);
        m_icon->setInsertPolicy(QComboBox::NoInsert);
        for (const char *name : {"transform-scale", "zoom-out", "document-send", "view-preview", "archive-insert", "globe", "image-jpeg",
                                 "image-png", "image-x-generic", "object-rotate-right", "object-rotate-left", "transform-rotate",
                                 "object-flip-horizontal", "object-flip-vertical", "rotation-allowed", "edit-clear-all", "exifinfo",
                                 "mail-attachment", "smartphone", "camera-photo", "photo", "document-export"}) {
            const QString n = QString::fromLatin1(name);
            m_icon->addItem(QIcon::fromTheme(n), n);
        }
        f->addRow(T("Name:"), m_name);
        f->addRow(T("Icon:"), m_icon);
        f->addRow(T("Group:"), m_group);
        f->addRow(QString(), m_inMenu);
        root->addWidget(m_general);
        connect(m_name, &QLineEdit::textEdited, this, &PresetForm::emitChanged);
        connect(m_group, &QComboBox::currentIndexChanged, this, &PresetForm::emitChanged);
        connect(m_inMenu, &QCheckBox::toggled, this, &PresetForm::emitChanged);
        connect(m_icon, &QComboBox::currentTextChanged, this, &PresetForm::emitChanged);
    }

    // Image
    auto *image = new QGroupBox(T("Image"), this);
    auto *fi = new QFormLayout(image);
    m_resizeMode = new QComboBox(image);
    m_resizeMode->addItems({T("Unchanged"), T("Longer side"), T("Percent"), T("Fit inside"), T("Fill and crop")});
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
    m_upscale = new QCheckBox(T("Enlarge smaller images"), image);
    m_transform = new QComboBox(image);
    m_transform->addItems({T("Unchanged"), T("Straighten using Exif orientation"), T("Rotate 90° clockwise"), T("Rotate 180°"),
                           T("Rotate 90° counter-clockwise"), T("Mirror horizontally"), T("Mirror vertically")});
    fi->addRow(T("Size:"), m_resizeMode);
    fi->addRow(QString(), sizeRow);
    fi->addRow(QString(), m_upscale);
    fi->addRow(T("Rotate:"), m_transform);
    root->addWidget(image);

    // File
    auto *file = new QGroupBox(T("File"), this);
    auto *ff = new QFormLayout(file);
    m_format = new QComboBox(file);
    m_format->addItems({T("Keep format"), QStringLiteral("JPEG"), QStringLiteral("PNG"), QStringLiteral("WebP"), QStringLiteral("AVIF")});
    m_setQuality = new QCheckBox(T("Quality:"), file);
    m_quality = new QSpinBox(file);
    m_quality->setRange(1, 100);
    m_quality->setValue(85);
    auto *qRow = new QHBoxLayout;
    qRow->addWidget(m_setQuality);
    qRow->addWidget(m_quality);
    qRow->addStretch();
    m_progressive = new QCheckBox(T("Progressive JPEG"), file);
    m_strip = new QCheckBox(T("Remove metadata (Exif, GPS, XMP, comments)"), file);
    m_keepIcc = new QCheckBox(T("Keep colour profile"), file);
    ff->addRow(T("Format:"), m_format);
    ff->addRow(QString(), qRow);
    ff->addRow(QString(), m_progressive);
    ff->addRow(QString(), m_strip);
    ff->addRow(QString(), m_keepIcc);
    root->addWidget(file);

    // Output
    auto *out = new QGroupBox(T("Save as"), this);
    auto *fo = new QFormLayout(out);
    m_suffix = new QLineEdit(out);
    m_suffix->setPlaceholderText(QStringLiteral("_1280"));
    m_subdir = new QLineEdit(out);
    m_subdir->setPlaceholderText(T("(same folder)"));
    m_overwrite = new QCheckBox(T("Overwrite existing files, including the original"), out);
    fo->addRow(T("Name suffix:"), m_suffix);
    fo->addRow(T("Subfolder:"), m_subdir);
    fo->addRow(QString(), m_overwrite);
    root->addWidget(out);
    root->addStretch();

    for (QComboBox *c : {m_resizeMode, m_transform, m_format})
        connect(c, &QComboBox::currentIndexChanged, this, &PresetForm::emitChanged);
    for (QSpinBox *s : {m_size1, m_size2, m_quality})
        connect(s, &QSpinBox::valueChanged, this, &PresetForm::emitChanged);
    for (QCheckBox *c : {m_upscale, m_setQuality, m_progressive, m_strip, m_keepIcc, m_overwrite})
        connect(c, &QCheckBox::toggled, this, &PresetForm::emitChanged);
    for (QLineEdit *e : {m_suffix, m_subdir})
        connect(e, &QLineEdit::textEdited, this, &PresetForm::emitChanged);
    updateEnabled();
}

void PresetForm::setPreset(const QJsonObject &preset)
{
    m_loading = true;
    m_preset = preset;
    const QJsonObject p = preset.value(QStringLiteral("params")).toObject();
    const QJsonObject o = preset.value(QStringLiteral("output")).toObject();

    if (m_general) {
        const QString name = preset.value(QStringLiteral("name")).toString();
        m_name->setText(preset.value(QStringLiteral("translate_name")).toBool() ? kniff::tr(name.toUtf8().constData()) : name);
        m_group->setCurrentIndex(std::max(0, m_group->findData(preset.value(QStringLiteral("group")).toString())));
        m_inMenu->setChecked(preset.value(QStringLiteral("in_menu")).toBool(true));
        m_icon->setCurrentText(preset.value(QStringLiteral("icon")).toString());
    }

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
    m_strip->setChecked(p.value(QStringLiteral("strip_metadata")).toBool());
    m_keepIcc->setChecked(p.value(QStringLiteral("keep_icc")).toBool(true));

    m_suffix->setText(o.value(QStringLiteral("suffix")).toString());
    m_subdir->setText(o.value(QStringLiteral("subdir")).toString());
    m_overwrite->setChecked(o.value(QStringLiteral("overwrite")).toBool());
    m_loading = false;
    updateEnabled();
}

QJsonObject PresetForm::preset() const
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
        preset.insert(QStringLiteral("group"), m_group->currentData().toString());
        preset.insert(QStringLiteral("in_menu"), m_inMenu->isChecked());
        const QString icon = m_icon->currentText().trimmed();
        if (icon.isEmpty())
            preset.remove(QStringLiteral("icon"));
        else
            preset.insert(QStringLiteral("icon"), icon);
    }

    QJsonObject p = preset.value(QStringLiteral("params")).toObject();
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
    p.insert(QStringLiteral("strip_metadata"), m_strip->isChecked());
    p.insert(QStringLiteral("keep_icc"), m_keepIcc->isChecked());
    preset.insert(QStringLiteral("params"), p);

    const QString subdir = m_subdir->text().trimmed();
    preset.insert(QStringLiteral("output"),
                  QJsonObject{{QStringLiteral("suffix"), m_suffix->text()},
                              {QStringLiteral("subdir"), subdir.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(subdir)},
                              {QStringLiteral("overwrite"), m_overwrite->isChecked()}});
    return preset;
}

void PresetForm::updateEnabled()
{
    const int rm = m_resizeMode->currentIndex();
    m_size1->setEnabled(rm != 0);
    m_size1->setSuffix(rm == 2 ? QStringLiteral(" %") : QStringLiteral(" px"));
    const bool box = rm == 3 || rm == 4;
    m_times->setVisible(box);
    m_size2->setVisible(box);
    m_size2->setSuffix(QStringLiteral(" px"));
    m_upscale->setEnabled(rm != 0);
    m_quality->setEnabled(m_setQuality->isChecked());
    m_keepIcc->setEnabled(m_strip->isChecked());
}

void PresetForm::emitChanged()
{
    updateEnabled();
    if (!m_loading)
        Q_EMIT changed();
}
