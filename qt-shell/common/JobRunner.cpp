#include "JobRunner.h"

#include <QMetaObject>
#include <QPointer>
#include <vector>

#include "Kniff.h"

namespace kniff {

JobRunner::JobRunner(StartFn start, QObject *parent)
    : QObject(parent)
    , m_start(start)
{
}

JobRunner::~JobRunner()
{
    if (m_job) {
        kniff_job_cancel(m_job);
        kniff_string_free(kniff_job_finish(m_job));
        m_job = nullptr;
    }
}

bool JobRunner::start(const QByteArray &presetJson, const QStringList &files)
{
    if (m_job)
        return false;
    std::vector<QByteArray> storage;
    storage.reserve(files.size());
    std::vector<const char *> ptrs;
    ptrs.reserve(files.size());
    for (const QString &f : files) {
        storage.push_back(f.toUtf8());
        ptrs.push_back(storage.back().constData());
    }
    m_job = m_start(presetJson.constData(), ptrs.data(), ptrs.size(), &JobRunner::onProgress, &JobRunner::onFraction, &JobRunner::onFinished, this);
    return m_job != nullptr;
}

void JobRunner::cancel()
{
    if (m_job)
        kniff_job_cancel(m_job);
}

void JobRunner::onProgress(void *ctx, size_t done, size_t total, int32_t status, const char *input, const char *output, const char *message)
{
    auto *self = static_cast<JobRunner *>(ctx);
    const QString in = QString::fromUtf8(input ? input : "");
    const QString out = QString::fromUtf8(output ? output : "");
    const QString msg = QString::fromUtf8(message ? message : "");
    QMetaObject::invokeMethod(
        self,
        [self, done, total, status, in, out, msg] {
            Q_EMIT self->fileDone(int(done), int(total), status, in, out, msg);
        },
        Qt::QueuedConnection);
}

void JobRunner::onFraction(void *ctx, double fraction)
{
    auto *self = static_cast<JobRunner *>(ctx);
    QMetaObject::invokeMethod(
        self,
        [self, fraction] {
            Q_EMIT self->fraction(fraction);
        },
        Qt::QueuedConnection);
}

void JobRunner::onFinished(void *ctx)
{
    auto *self = static_cast<JobRunner *>(ctx);
    QMetaObject::invokeMethod(self, &JobRunner::collect, Qt::QueuedConnection);
}

void JobRunner::collect()
{
    if (!m_job)
        return;
    KniffJob *job = m_job;
    m_job = nullptr;
    const QJsonObject summary = takeJson(kniff_job_finish(job)).object();
    Q_EMIT finished(summary);
}

QString formatBytes(qint64 bytes)
{
    if (bytes < 1024)
        return QStringLiteral("%1 B").arg(bytes);
    if (bytes < 1024 * 1024)
        return QStringLiteral("%1 kB").arg(double(bytes) / 1024.0, 0, 'f', 0);
    return QStringLiteral("%1 MB").arg(double(bytes) / (1024.0 * 1024.0), 0, 'f', 1);
}

} // namespace kniff
