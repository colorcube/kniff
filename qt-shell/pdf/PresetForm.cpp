#include "PresetForm.h"

#include <QComboBox>
#include <QFormLayout>
#include <QGroupBox>
#include <QLabel>
#include <QLineEdit>
#include <QSpinBox>
#include <QVBoxLayout>

#include "Kniff.h"

namespace {
// Values of the serde enums in kniff-pdf-ops/src/params.rs (tag "kind").
const char *const kTasks[] = {"merge", "split", "extract-pages", "rotate", "compress", "scan", "to-images", "extract-images", "extract-text"};
const int kDegrees[] = {90, -90, 180};
const char *const kCompress[] = {"standard", "mobile"};
// Scan modes: colours 2/4/8/16, then JPEG.
const int kScanColors[] = {2, 4, 8, 16, 0};
const int kDpis[] = {72, 96, 150, 200, 300, 600};

template<typename T, size_t N>
int indexOf(const T (&values)[N], const T &v, int fallback = 0)
{
    for (size_t i = 0; i < N; ++i)
        if (values[i] == v)
            return int(i);
    return fallback;
}

template<size_t N>
int indexOfStr(const char *const (&values)[N], const QString &v, int fallback = 0)
{
    for (size_t i = 0; i < N; ++i)
        if (v == QLatin1String(values[i]))
            return int(i);
    return fallback;
}

QStringList iconNames()
{
    return {QStringLiteral("merge"),          QStringLiteral("split"),         QStringLiteral("edit-cut"),
            QStringLiteral("object-rotate-right"), QStringLiteral("object-rotate-left"), QStringLiteral("transform-rotate"),
            QStringLiteral("archive-insert"), QStringLiteral("view-preview"),  QStringLiteral("document-scan"),
            QStringLiteral("image-png"),      QStringLiteral("image-jpeg"),    QStringLiteral("insert-image"),
            QStringLiteral("text-plain"),     QStringLiteral("document-export"), QStringLiteral("application-pdf")};
}
}

PdfPresetForm::PdfPresetForm(Mode mode, const QJsonArray &groups, QWidget *parent)
    : PresetFormBase(mode, groups, iconNames(), parent)
{
    auto *box = new QGroupBox(QStringLiteral("PDF"), this);
    auto *f = new QFormLayout(box);
    m_task = new QComboBox(box);
    m_task->addItems({TR("Merge into one PDF"), TR("Split"), TR("Extract pages"), TR("Rotate pages"), TR("Compress"), TR("Compress scans"),
                      TR("Pages as images"), TR("Extract images"), TR("Extract text")});

    m_everyLabel = new QLabel(TR("Pages per file:"), box);
    m_every = new QSpinBox(box);
    m_every->setRange(1, 10000);
    m_pagesLabel = new QLabel(TR("Pages:"), box);
    m_pages = new QLineEdit(box);
    m_pages->setPlaceholderText(TR("e.g. 1-3, 5, 8-  or  odd, even, last"));
    m_degreesLabel = new QLabel(TR("Rotate:"), box);
    m_degrees = new QComboBox(box);
    m_degrees->addItems({TR("90° clockwise"), TR("90° counter-clockwise"), QStringLiteral("180°")});
    m_compressLabel = new QLabel(TR("Images:"), box);
    m_compress = new QComboBox(box);
    m_compress->addItems({TR("150 dpi, for printing at home"), TR("96 dpi, for reading on screen")});
    m_scanModeLabel = new QLabel(TR("Colours:"), box);
    m_scanMode = new QComboBox(box);
    m_scanMode->addItems({TR("Black and white"), TR("4 colours"), TR("8 colours"), TR("16 colours"), TR("JPEG (photos)")});
    m_scanMode->setToolTip(TR("Only pages without text (scans) are changed. Few colours suit printed text, JPEG suits photos."));
    m_qualityLabel = new QLabel(TR("JPEG quality:"), box);
    m_quality = new QSpinBox(box);
    m_quality->setRange(10, 95);
    m_formatLabel = new QLabel(TR("Format:"), box);
    m_format = new QComboBox(box);
    m_format->addItems({QStringLiteral("PNG"), QStringLiteral("JPEG")});
    m_dpiLabel = new QLabel(TR("Resolution:"), box);
    m_dpi = new QComboBox(box);
    for (int d : kDpis)
        m_dpi->addItem(QStringLiteral("%1 dpi").arg(d));

    f->addRow(TR("Task:"), m_task);
    f->addRow(m_everyLabel, m_every);
    f->addRow(m_pagesLabel, m_pages);
    f->addRow(m_degreesLabel, m_degrees);
    f->addRow(m_compressLabel, m_compress);
    f->addRow(m_scanModeLabel, m_scanMode);
    f->addRow(m_qualityLabel, m_quality);
    f->addRow(m_formatLabel, m_format);
    f->addRow(m_dpiLabel, m_dpi);
    contentLayout()->addWidget(box);

    for (QComboBox *c : {m_task, m_degrees, m_compress, m_scanMode, m_format, m_dpi})
        connect(c, &QComboBox::currentIndexChanged, this, &PdfPresetForm::emitChanged);
    for (QSpinBox *s : {m_every, m_quality})
        connect(s, &QSpinBox::valueChanged, this, &PdfPresetForm::emitChanged);
    connect(m_pages, &QLineEdit::textEdited, this, &PdfPresetForm::emitChanged);
    finishLayout();
}

void PdfPresetForm::loadParams(const QJsonObject &p)
{
    const QJsonObject a = p.value(QStringLiteral("action")).toObject();
    const QString kind = a.value(QStringLiteral("kind")).toString(QStringLiteral("compress"));
    m_task->setCurrentIndex(indexOfStr(kTasks, kind, 4));
    m_every->setValue(a.value(QStringLiteral("every")).toInt(1));
    m_pages->setText(a.value(QStringLiteral("pages")).toString(QStringLiteral("1")));
    m_degrees->setCurrentIndex(indexOf(kDegrees, a.value(QStringLiteral("degrees")).toInt(90)));
    m_compress->setCurrentIndex(indexOfStr(kCompress, a.value(QStringLiteral("preset")).toString()));
    const QJsonObject scan = a.value(QStringLiteral("mode")).toObject();
    if (scan.value(QStringLiteral("kind")).toString() == QLatin1String("jpeg")) {
        m_scanMode->setCurrentIndex(4);
        m_quality->setValue(scan.value(QStringLiteral("quality")).toInt(50));
    } else {
        m_scanMode->setCurrentIndex(indexOf(kScanColors, scan.value(QStringLiteral("colors")).toInt(8), 2));
        m_quality->setValue(50);
    }
    m_format->setCurrentIndex(a.value(QStringLiteral("format")).toString() == QLatin1String("jpeg") ? 1 : 0);
    m_dpi->setCurrentIndex(indexOf(kDpis, a.value(QStringLiteral("dpi")).toInt(150), 2));
}

QJsonObject PdfPresetForm::storeParams(QJsonObject p) const
{
    const QString kind = QLatin1String(kTasks[m_task->currentIndex()]);
    QJsonObject a{{QStringLiteral("kind"), kind}};
    if (kind == QLatin1String("merge"))
        a.insert(QStringLiteral("keep_order"), false);
    else if (kind == QLatin1String("split"))
        a.insert(QStringLiteral("every"), m_every->value());
    else if (kind == QLatin1String("extract-pages"))
        a.insert(QStringLiteral("pages"), m_pages->text().trimmed().isEmpty() ? QStringLiteral("1") : m_pages->text().trimmed());
    else if (kind == QLatin1String("rotate"))
        a.insert(QStringLiteral("degrees"), kDegrees[m_degrees->currentIndex()]);
    else if (kind == QLatin1String("compress"))
        a.insert(QStringLiteral("preset"), QLatin1String(kCompress[m_compress->currentIndex()]));
    else if (kind == QLatin1String("scan")) {
        a.insert(QStringLiteral("dpi"), kDpis[m_dpi->currentIndex()]);
        const int colors = kScanColors[m_scanMode->currentIndex()];
        a.insert(QStringLiteral("mode"),
                 colors ? QJsonObject{{QStringLiteral("kind"), QStringLiteral("colors")}, {QStringLiteral("colors"), colors}}
                        : QJsonObject{{QStringLiteral("kind"), QStringLiteral("jpeg")}, {QStringLiteral("quality"), m_quality->value()}});
    } else if (kind == QLatin1String("to-images")) {
        a.insert(QStringLiteral("format"), m_format->currentIndex() == 1 ? QStringLiteral("jpeg") : QStringLiteral("png"));
        a.insert(QStringLiteral("dpi"), kDpis[m_dpi->currentIndex()]);
    }
    p.insert(QStringLiteral("action"), a);
    return p;
}

void PdfPresetForm::row(QWidget *label, QWidget *field, bool visible)
{
    label->setVisible(visible);
    field->setVisible(visible);
}

void PdfPresetForm::updateEnabled()
{
    const QString kind = QLatin1String(kTasks[m_task->currentIndex()]);
    const bool scan = kind == QLatin1String("scan");
    row(m_everyLabel, m_every, kind == QLatin1String("split"));
    row(m_pagesLabel, m_pages, kind == QLatin1String("extract-pages"));
    row(m_degreesLabel, m_degrees, kind == QLatin1String("rotate"));
    row(m_compressLabel, m_compress, kind == QLatin1String("compress"));
    row(m_scanModeLabel, m_scanMode, scan);
    row(m_qualityLabel, m_quality, scan && m_scanMode->currentIndex() == 4);
    row(m_formatLabel, m_format, kind == QLatin1String("to-images"));
    row(m_dpiLabel, m_dpi, scan || kind == QLatin1String("to-images"));
}
