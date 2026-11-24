#include "MetadataDialog.h"

#include <QApplication>
#include <QClipboard>
#include <QDesktopServices>
#include <QDialogButtonBox>
#include <QFileInfo>
#include <QHeaderView>
#include <QJsonArray>
#include <QLabel>
#include <QListWidget>
#include <QPushButton>
#include <QSplitter>
#include <QTreeWidget>
#include <QUrl>
#include <QVBoxLayout>

#include "Kniff.h"

MetadataDialog::MetadataDialog(const QStringList &files, QWidget *parent)
    : QDialog(parent)
    , m_files(files)
{
    setWindowTitle(TR("Show metadata"));
    resize(files.size() > 1 ? 820 : 560, 560);

    m_tree = new QTreeWidget(this);
    m_tree->setColumnCount(2);
    m_tree->setHeaderHidden(true);
    m_tree->setRootIsDecorated(false);
    m_tree->setSelectionMode(QAbstractItemView::ExtendedSelection);
    m_tree->header()->setSectionResizeMode(0, QHeaderView::ResizeToContents);
    m_tree->setWordWrap(true);
    m_note = new QLabel(this);
    m_note->setWordWrap(true);

    auto *right = new QWidget(this);
    auto *rightLay = new QVBoxLayout(right);
    rightLay->setContentsMargins(0, 0, 0, 0);
    rightLay->addWidget(m_tree, 1);
    rightLay->addWidget(m_note);

    auto *buttons = new QDialogButtonBox(QDialogButtonBox::Close, this);
    buttons->button(QDialogButtonBox::Close)->setText(TR("Close"));
    auto *copy = buttons->addButton(TR("Copy"), QDialogButtonBox::ActionRole);
    copy->setIcon(QIcon::fromTheme(QStringLiteral("edit-copy")));
    m_map = buttons->addButton(TR("Show on map"), QDialogButtonBox::ActionRole);
    m_map->setIcon(QIcon::fromTheme(QStringLiteral("globe")));
    connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
    connect(copy, &QPushButton::clicked, this, &MetadataDialog::copyToClipboard);
    connect(m_map, &QPushButton::clicked, this, &MetadataDialog::openMap);

    auto *root = new QVBoxLayout(this);
    if (files.size() > 1) {
        m_list = new QListWidget(this);
        for (const QString &f : files)
            m_list->addItem(QFileInfo(f).fileName());
        auto *split = new QSplitter(this);
        split->addWidget(m_list);
        split->addWidget(right);
        split->setStretchFactor(1, 1);
        split->setSizes({240, 580});
        root->addWidget(split, 1);
        connect(m_list, &QListWidget::currentRowChanged, this, &MetadataDialog::showFile);
        m_list->setCurrentRow(0);
    } else {
        root->addWidget(right, 1);
        showFile(0);
    }
    root->addWidget(buttons);
}

void MetadataDialog::showFile(int index)
{
    m_tree->clear();
    if (index < 0 || index >= m_files.size())
        return;
    m_current = kniff::takeJson(kniff_image_metadata_json(m_files.at(index).toUtf8().constData())).object();

    const QString error = m_current.value(QStringLiteral("error")).toString();
    QFont bold = m_tree->font();
    bold.setBold(true);
    for (const auto &sv : m_current.value(QStringLiteral("sections")).toArray()) {
        const QJsonObject sec = sv.toObject();
        auto *head = new QTreeWidgetItem(m_tree, {sec.value(QStringLiteral("title")).toString()});
        head->setFont(0, bold);
        head->setFirstColumnSpanned(true);
        for (const auto &rv : sec.value(QStringLiteral("rows")).toArray()) {
            const QJsonArray row = rv.toArray();
            auto *item = new QTreeWidgetItem(head, {row.at(0).toString(), row.at(1).toString()});
            item->setToolTip(1, row.at(1).toString());
        }
    }
    m_tree->expandAll();

    if (!error.isEmpty())
        m_note->setText(error);
    else if (!m_current.value(QStringLiteral("has_metadata")).toBool())
        m_note->setText(TR("This file contains no metadata."));
    else
        m_note->clear();
    m_note->setVisible(!m_note->text().isEmpty());
    m_map->setEnabled(m_current.value(QStringLiteral("gps")).isObject());
}

void MetadataDialog::copyToClipboard()
{
    QStringList lines;
    if (m_list && m_list->currentItem())
        lines << m_list->currentItem()->text();
    for (int i = 0; i < m_tree->topLevelItemCount(); ++i) {
        const QTreeWidgetItem *sec = m_tree->topLevelItem(i);
        lines << QString() << sec->text(0);
        for (int j = 0; j < sec->childCount(); ++j)
            lines << QStringLiteral("  %1: %2").arg(sec->child(j)->text(0), sec->child(j)->text(1));
    }
    QApplication::clipboard()->setText(lines.join(QLatin1Char('\n')).trimmed());
}

void MetadataDialog::openMap()
{
    const QJsonObject gps = m_current.value(QStringLiteral("gps")).toObject();
    const double lat = gps.value(QStringLiteral("latitude")).toDouble();
    const double lon = gps.value(QStringLiteral("longitude")).toDouble();
    QDesktopServices::openUrl(QUrl(QStringLiteral("https://www.openstreetmap.org/?mlat=%1&mlon=%2#map=16/%1/%2")
                                       .arg(lat, 0, 'f', 6)
                                       .arg(lon, 0, 'f', 6)));
}
