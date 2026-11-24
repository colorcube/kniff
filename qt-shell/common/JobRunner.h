// Runs a Rust batch job and forwards its callbacks (from worker threads) to the GUI thread.
#pragma once

#include <QJsonObject>
#include <QObject>
#include <QStringList>

#include "kniff_ffi.h"

namespace kniff {

class JobRunner : public QObject
{
    Q_OBJECT
public:
    // `start` is the tool's job entry point (e.g. kniff_image_job_start).
    using StartFn = KniffJobStartFn;

    explicit JobRunner(StartFn start, QObject *parent = nullptr);
    ~JobRunner() override;

    bool start(const QByteArray &presetJson, const QStringList &files);
    void cancel();
    bool isRunning() const { return m_job != nullptr; }

Q_SIGNALS:
    void fileDone(int done, int total, int status, const QString &input, const QString &output, const QString &message);
    // Overall progress 0..1 including progress within a file (sequential tools).
    void fraction(double overall);
    // Summary as returned by kniff_job_finish.
    void finished(const QJsonObject &summary);

private:
    static void onProgress(void *ctx, size_t done, size_t total, int32_t status, const char *input, const char *output, const char *message);
    static void onFraction(void *ctx, double fraction);
    static void onFinished(void *ctx);
    void collect();

    StartFn m_start;
    KniffJob *m_job = nullptr;
};

} // namespace kniff
