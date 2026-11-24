// Small helpers around the Rust C ABI shared by all kniff shells.
#pragma once

#include <QJsonDocument>
#include <QString>

#include "kniff_ffi.h"

namespace kniff {

// Takes ownership of a string returned by the Rust side.
inline QString takeString(char *s)
{
    if (!s)
        return {};
    QString out = QString::fromUtf8(s);
    kniff_string_free(s);
    return out;
}

inline QJsonDocument takeJson(char *s)
{
    if (!s)
        return {};
    QJsonDocument doc = QJsonDocument::fromJson(QByteArray(s));
    kniff_string_free(s);
    return doc;
}

// Translation domain of the running tool ("image", "pdf", ...). Set once in main().
inline QByteArray &domain()
{
    static QByteArray d = "common";
    return d;
}

// Translate a msgid of the tool's domain (falls back to "common", then English).
inline QString tr(const char *msgid)
{
    return takeString(kniff_tr(domain().constData(), msgid));
}

// tr() with {0}, {1}, ... placeholders.
template<typename... Args>
QString trf(const char *msgid, const Args &...args)
{
    QString s = tr(msgid);
    int i = 0;
    ((s.replace(QStringLiteral("{%1}").arg(i++), args)), ...);
    return s;
}

QString formatBytes(qint64 bytes);

} // namespace kniff

// Marker for xgettext (scripts/update-pot.sh): TR("…") is translated at runtime.
#define TR(msgid) kniff::tr(msgid)
// Marks a msgid for xgettext without translating it (translated later with kniff::tr).
#define N_(msgid) msgid
