// One run from the service menu: progress window (only if it takes a moment), cancel,
// a desktop notification at the end ("Show in folder"), an error list if something failed.
#pragma once

#include <QJsonObject>
#include <QObject>
#include <QPointer>
#include <QStringList>

#include "JobRunner.h"

class QDialog;
class QLabel;
class QProgressBar;
class QTimer;

namespace kniff {

class BatchSession : public QObject
{
    Q_OBJECT
public:
    BatchSession(JobRunner::StartFn start, const QString &title, const QString &desktopEntry, const QString &icon, QObject *parent = nullptr);

    // Returns false if the job could not start (invalid preset).
    bool run(const QByteArray &presetJson, const QStringList &files);

Q_SIGNALS:
    // Everything is done (including the notification); the application can quit.
    void done();

private Q_SLOTS:
    // org.freedesktop.Notifications signals
    void onAction(uint id, const QString &key);
    void onClosed(uint id, uint reason);

private:
    void onFileDone(int done, int total, int status, const QString &input, const QString &output, const QString &message);
    void onFraction(double overall);
    void onFinished(const QJsonObject &summary);
    void showProgress();
    void notify(const QString &summary, const QString &body, const QStringList &outputs);
    void showErrors(const QJsonObject &summary);

    JobRunner *m_runner;
    QString m_title;
    QString m_desktopEntry;
    QString m_icon;
    QPointer<QDialog> m_dialog;
    QLabel *m_label = nullptr;
    QProgressBar *m_bar = nullptr;
    QTimer *m_showTimer;
    int m_total = 0;
    QStringList m_files;
    // Sequential tools report progress within a file; the bar then shows 0..1000.
    bool m_fine = false;
    QStringList m_skipped;
    uint m_notificationId = 0;
    QStringList m_outputs;
};

} // namespace kniff
