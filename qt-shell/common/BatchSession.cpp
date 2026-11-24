#include "BatchSession.h"

#include <QDBusConnection>
#include <QDBusMessage>
#include <QDBusReply>
#include <QDialog>
#include <QDialogButtonBox>
#include <QFileInfo>
#include <QJsonArray>
#include <QLabel>
#include <QMessageBox>
#include <QProgressBar>
#include <QPushButton>
#include <QTimer>
#include <QUrl>
#include <QVBoxLayout>

#include "Kniff.h"

namespace kniff {

namespace {
const QString kNotifyService = QStringLiteral("org.freedesktop.Notifications");
const QString kNotifyPath = QStringLiteral("/org/freedesktop/Notifications");
const QString kNotifyIface = QStringLiteral("org.freedesktop.Notifications");
// Wait this long for a click on the notification before quitting.
constexpr int kNotificationLingerMs = 60 * 1000;
// Only show a progress window for jobs that take a noticeable time.
constexpr int kProgressDelayMs = 600;
}

BatchSession::BatchSession(JobRunner::StartFn start, const QString &title, const QString &desktopEntry, const QString &icon, QObject *parent)
    : QObject(parent)
    , m_runner(new JobRunner(start, this))
    , m_title(title)
    , m_desktopEntry(desktopEntry)
    , m_icon(icon)
    , m_showTimer(new QTimer(this))
{
    m_showTimer->setSingleShot(true);
    connect(m_showTimer, &QTimer::timeout, this, &BatchSession::showProgress);
    connect(m_runner, &JobRunner::fileDone, this, &BatchSession::onFileDone);
    connect(m_runner, &JobRunner::finished, this, &BatchSession::onFinished);
    connect(m_runner, &JobRunner::fraction, this, &BatchSession::onFraction);
}

bool BatchSession::run(const QByteArray &presetJson, const QStringList &files)
{
    m_total = int(files.size());
    m_files = files;
    if (!m_runner->start(presetJson, files))
        return false;
    m_showTimer->start(kProgressDelayMs);
    return true;
}

void BatchSession::showProgress()
{
    if (!m_runner->isRunning())
        return;
    auto *dlg = new QDialog;
    dlg->setAttribute(Qt::WA_DeleteOnClose);
    dlg->setWindowTitle(m_title);
    dlg->setWindowIcon(QIcon::fromTheme(m_icon));
    dlg->setMinimumWidth(420);
    auto *lay = new QVBoxLayout(dlg);
    m_label = new QLabel(trf("Processing {0} files…", QString::number(m_total)), dlg);
    m_label->setTextFormat(Qt::PlainText);
    m_label->setWordWrap(true);
    m_bar = new QProgressBar(dlg);
    m_bar->setRange(0, m_total);
    auto *buttons = new QDialogButtonBox(QDialogButtonBox::Cancel, dlg);
    buttons->button(QDialogButtonBox::Cancel)->setText(TR("Cancel"));
    connect(buttons, &QDialogButtonBox::rejected, this, [this] {
        m_runner->cancel();
        if (m_label)
            m_label->setText(TR("Cancelling…"));
    });
    lay->addWidget(m_label);
    lay->addWidget(m_bar);
    lay->addWidget(buttons);
    m_dialog = dlg;
    dlg->show();
}

void BatchSession::onFraction(double overall)
{
    m_fine = true;
    if (!m_dialog || !m_bar || !m_label)
        return;
    m_bar->setRange(0, 1000);
    m_bar->setValue(int(overall * 1000.0));
    const int index = std::min(int(overall * m_total), m_total - 1);
    if (index >= 0 && index < m_files.size())
        m_label->setText(trf("{0} of {1}: {2}", QString::number(index + 1), QString::number(m_total), QFileInfo(m_files.at(index)).fileName()));
}

void BatchSession::onFileDone(int done, int total, int status, const QString &input, const QString &, const QString &message)
{
    if (status == KNIFF_SKIPPED)
        m_skipped << QStringLiteral("%1: %2").arg(QFileInfo(input).fileName(), message);
    if (m_fine)
        return;
    if (m_dialog && m_bar && m_label) {
        m_bar->setMaximum(total);
        m_bar->setValue(done);
        m_label->setText(trf("{0} of {1}: {2}", QString::number(done), QString::number(total), QFileInfo(input).fileName()));
    }
}

void BatchSession::onFinished(const QJsonObject &summary)
{
    m_showTimer->stop();
    if (m_dialog)
        m_dialog->close();

    const int ok = summary.value(QStringLiteral("succeeded")).toInt();
    const int skipped = summary.value(QStringLiteral("skipped")).toInt();
    const int failed = summary.value(QStringLiteral("failed")).toInt();
    const bool cancelled = summary.value(QStringLiteral("cancelled")).toBool();
    const qint64 before = qint64(summary.value(QStringLiteral("bytes_before")).toDouble());
    const qint64 after = qint64(summary.value(QStringLiteral("bytes_after")).toDouble());
    QStringList outputs;
    for (const auto &v : summary.value(QStringLiteral("outputs")).toArray())
        outputs << v.toString();

    if (failed > 0) {
        showErrors(summary);
        Q_EMIT done();
        return;
    }

    QString head;
    if (cancelled)
        head = trf("Cancelled after {0} files", QString::number(ok + skipped));
    else if (ok == 1)
        head = trf("Saved {0}", QFileInfo(outputs.value(0)).fileName());
    else
        head = trf("{0} files saved", QString::number(ok));

    QStringList body;
    if (ok > 0 && before > 0)
        body << trf("{0} → {1}", formatBytes(before), formatBytes(after));
    if (!m_skipped.isEmpty())
        body << trf("{0} files unchanged:", QString::number(m_skipped.size())) << m_skipped.mid(0, 5);
    if (ok == 0 && !m_skipped.isEmpty() && !cancelled)
        head = TR("No files changed");
    notify(head, body.join(QLatin1Char('\n')), outputs);
}

void BatchSession::notify(const QString &summary, const QString &body, const QStringList &outputs)
{
    QDBusConnection bus = QDBusConnection::sessionBus();
    if (!bus.isConnected()) {
        Q_EMIT done();
        return;
    }
    m_outputs = outputs;
    QStringList actions;
    if (!outputs.isEmpty())
        actions << QStringLiteral("default") << TR("Show in folder");
    QVariantMap hints;
    hints.insert(QStringLiteral("desktop-entry"), m_desktopEntry);

    QDBusMessage msg = QDBusMessage::createMethodCall(kNotifyService, kNotifyPath, kNotifyIface, QStringLiteral("Notify"));
    msg << m_title << uint(0) << m_icon << summary << body << actions << hints << int(-1);
    QDBusReply<uint> reply = bus.call(msg);
    if (!reply.isValid() || actions.isEmpty()) {
        Q_EMIT done();
        return;
    }
    m_notificationId = reply.value();
    bus.connect(kNotifyService, kNotifyPath, kNotifyIface, QStringLiteral("ActionInvoked"), this, SLOT(onAction(uint, QString)));
    bus.connect(kNotifyService, kNotifyPath, kNotifyIface, QStringLiteral("NotificationClosed"), this, SLOT(onClosed(uint, uint)));
    QTimer::singleShot(kNotificationLingerMs, this, &BatchSession::done);
}

void BatchSession::onAction(uint id, const QString &)
{
    if (id != m_notificationId)
        return;
    QStringList uris;
    for (const QString &p : std::as_const(m_outputs))
        uris << QUrl::fromLocalFile(p).toString();
    QDBusMessage msg = QDBusMessage::createMethodCall(QStringLiteral("org.freedesktop.FileManager1"),
                                                      QStringLiteral("/org/freedesktop/FileManager1"),
                                                      QStringLiteral("org.freedesktop.FileManager1"),
                                                      QStringLiteral("ShowItems"));
    msg << uris << QString();
    QDBusConnection::sessionBus().call(msg, QDBus::NoBlock);
    Q_EMIT done();
}

void BatchSession::onClosed(uint id, uint)
{
    if (id == m_notificationId)
        Q_EMIT done();
}

void BatchSession::showErrors(const QJsonObject &summary)
{
    const QJsonArray errors = summary.value(QStringLiteral("errors")).toArray();
    QStringList lines;
    for (const auto &v : errors) {
        const QJsonObject e = v.toObject();
        lines << QStringLiteral("%1: %2").arg(e.value(QStringLiteral("file")).toString(), e.value(QStringLiteral("message")).toString());
    }
    QMessageBox box(QMessageBox::Warning, m_title,
                    trf("{0} of {1} files could not be processed.", QString::number(errors.size()), QString::number(m_total)));
    box.setWindowIcon(QIcon::fromTheme(m_icon));
    box.setInformativeText(lines.mid(0, 3).join(QLatin1Char('\n')));
    if (lines.size() > 3)
        box.setDetailedText(lines.join(QLatin1Char('\n')));
    box.exec();
}

} // namespace kniff
