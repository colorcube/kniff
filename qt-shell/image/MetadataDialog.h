// "Show metadata": readable fields of one or more images (read-only).
#pragma once

#include <QDialog>
#include <QJsonObject>
#include <QStringList>

class QLabel;
class QListWidget;
class QPushButton;
class QTreeWidget;

class MetadataDialog : public QDialog
{
    Q_OBJECT
public:
    explicit MetadataDialog(const QStringList &files, QWidget *parent = nullptr);

private:
    void showFile(int index);
    void copyToClipboard();
    void openMap();

    QStringList m_files;
    QJsonObject m_current;
    QListWidget *m_list = nullptr;
    QTreeWidget *m_tree;
    QLabel *m_note;
    QPushButton *m_map;
};
