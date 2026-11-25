// "Merge…": put the selected PDFs in order before merging.
#pragma once

#include <QDialog>
#include <QStringList>

class QListWidget;

class MergeDialog : public QDialog
{
    Q_OBJECT
public:
    explicit MergeDialog(const QStringList &files, QWidget *parent = nullptr);
    QStringList files() const;

private:
    void move(int delta);
    QListWidget *m_list;
};
