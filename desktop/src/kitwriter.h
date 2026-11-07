#pragma once

#include <QString>
#include <QVariantMap>

// The Emergency Kit as a PDF: e-mail, server, Secret Key, the pinned server
// fingerprint, a QR code with the sign-in details and a box to write the
// master password by hand. Written beside the target and renamed into place.
namespace KitWriter {
// Text of the QR printed on the Kit. Scanning it on a new device fills in the
// sign-in form; the master password is never part of it.
QString qrText(const QVariantMap &kit);
bool write(const QString &path, const QVariantMap &kit, const QByteArray &qrSvg, QString *error);
}  // namespace KitWriter
