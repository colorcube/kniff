// PDF-specific part of the preset editor: the task and its options.
#pragma once

#include "PresetFormBase.h"

class QComboBox;
class QLabel;
class QLineEdit;
class QSpinBox;

class PdfPresetForm : public kniff::PresetFormBase
{
    Q_OBJECT
public:
    PdfPresetForm(Mode mode, const QJsonArray &groups, QWidget *parent = nullptr);

protected:
    void loadParams(const QJsonObject &params) override;
    QJsonObject storeParams(QJsonObject params) const override;
    void updateEnabled() override;

private:
    void row(QWidget *label, QWidget *field, bool visible);

    QComboBox *m_task;
    QLabel *m_everyLabel;
    QSpinBox *m_every;
    QLabel *m_pagesLabel;
    QLineEdit *m_pages;
    QLabel *m_degreesLabel;
    QComboBox *m_degrees;
    QLabel *m_compressLabel;
    QComboBox *m_compress;
    QLabel *m_scanModeLabel;
    QComboBox *m_scanMode;
    QLabel *m_qualityLabel;
    QSpinBox *m_quality;
    QLabel *m_formatLabel;
    QComboBox *m_format;
    QLabel *m_dpiLabel;
    QComboBox *m_dpi;
};
