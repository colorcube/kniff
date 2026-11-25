#include "MergeDialog.h"

#include <QCollator>
#include <QDialogButtonBox>
#include <QFileInfo>
#include <QHBoxLayout>
#include <QIcon>
#include <QLabel>
#include <QListWidget>
#include <QPushButton>
#include <QVBoxLayout>
#include <algorithm>

#include "Kniff.h"

MergeDialog::MergeDialog(const QStringList &files, QWidget *parent)
    : QDialog(parent)
{
    setWindowTitle(TR("Merge PDFs"));
    resize(460, 380);

    // Start in the order a file manager shows them: by name, numbers in order.
    QStringList sorted = files;
    QCollator collator;
    collator.setNumericMode(true);
    collator.setCaseSensitivity(Qt::CaseInsensitive);
    std::sort(sorted.begin(), sorted.end(), [&](const QString &a, const QString &b) {
        return collator.compare(QFileInfo(a).fileName(), QFileInfo(b).fileName()) < 0;
    });

    auto *hint = new QLabel(TR("Drag the files into the order of the merged PDF."), this);
    hint->setWordWrap(true);
    m_list = new QListWidget(this);
    m_list->setDragDropMode(QAbstractItemView::InternalMove);
    m_list->setSelectionMode(QAbstractItemView::SingleSelection);
    for (const QString &f : sorted) {
        auto *item = new QListWidgetItem(QIcon::fromTheme(QStringLiteral("application-pdf")), QFileInfo(f).fileName(), m_list);
        item->setData(Qt::UserRole, f);
        item->setToolTip(f);
    }
    m_list->setCurrentRow(0);

    auto *up = new QPushButton(QIcon::fromTheme(QStringLiteral("go-up")), TR("Move up"), this);
    auto *down = new QPushButton(QIcon::fromTheme(QStringLiteral("go-down")), TR("Move down"), this);
    connect(up, &QPushButton::clicked, this, [this] { move(-1); });
    connect(down, &QPushButton::clicked, this, [this] { move(+1); });
    auto *side = new QVBoxLayout;
    side->addWidget(up);
    side->addWidget(down);
    side->addStretch();
    auto *mid = new QHBoxLayout;
    mid->addWidget(m_list, 1);
    mid->addLayout(side);

    auto *buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel, this);
    buttons->button(QDialogButtonBox::Ok)->setText(TR("Merge"));
    buttons->button(QDialogButtonBox::Ok)->setIcon(QIcon::fromTheme(QStringLiteral("merge")));
    buttons->button(QDialogButtonBox::Cancel)->setText(TR("Cancel"));
    connect(buttons, &QDialogButtonBox::accepted, this, &QDialog::accept);
    connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);

    auto *root = new QVBoxLayout(this);
    root->addWidget(hint);
    root->addLayout(mid, 1);
    root->addWidget(buttons);
}

void MergeDialog::move(int delta)
{
    const int row = m_list->currentRow();
    const int to = row + delta;
    if (row < 0 || to < 0 || to >= m_list->count())
        return;
    QListWidgetItem *item = m_list->takeItem(row);
    m_list->insertItem(to, item);
    m_list->setCurrentRow(to);
}

QStringList MergeDialog::files() const
{
    QStringList out;
    for (int i = 0; i < m_list->count(); ++i)
        out << m_list->item(i)->data(Qt::UserRole).toString();
    return out;
}
