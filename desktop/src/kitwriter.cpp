#include "kitwriter.h"

#include <QCoreApplication>
#include <QDate>
#include <QFile>
#include <QLocale>
#include <QPageSize>
#include <QPainter>
#include <QPdfWriter>
#include <QSvgRenderer>

namespace {
QString tr(const char *text) { return QCoreApplication::translate("KitWriter", text); }
}  // namespace

QString KitWriter::qrText(const QVariantMap &kit) {
    return QStringLiteral("omapasswd-kit:1:%1|%2|%3")
        .arg(kit.value("server_url").toString(), kit.value("email").toString(), kit.value("secret_key").toString());
}

bool KitWriter::write(const QString &path, const QVariantMap &kit, const QByteArray &qrSvg, QString *error) {
    const QString tmp = path + ".tmp";
    {
        QPdfWriter pdf(tmp);
        pdf.setPageSize(QPageSize(QPageSize::A4));
        pdf.setResolution(300);
        pdf.setTitle(tr("omapasswd Emergency Kit"));
        pdf.setCreator("omapasswd");
        QPainter p;
        if (!p.begin(&pdf)) {
            if (error)
                *error = tr("Could not write the PDF.");
            return false;
        }
        const int w = pdf.width();
        const int margin = 180;
        int y = margin;
        auto font = [&](int pt, bool bold = false, bool mono = false) {
            QFont f(mono ? "monospace" : "sans-serif");
            f.setPointSize(pt);
            f.setBold(bold);
            p.setFont(f);
            return QFontMetrics(f, &pdf).height();
        };
        y += font(24, true);
        p.drawText(margin, y, tr("omapasswd Emergency Kit"));
        y += font(10);
        p.drawText(margin, y, tr("Created on %1").arg(QLocale().toString(QDate::currentDate(), QLocale::LongFormat)));
        y += 40;
        font(10);
        const QRect intro(margin, y, w - 2 * margin, 260);
        p.drawText(intro, Qt::TextWordWrap,
                   tr("Keep this sheet somewhere safe. With it and your master password you can sign in on a new "
                      "device. The Secret Key never leaves your devices: the server can't recover it for you."));
        y += 300;

        auto field = [&](const QString &label, const QString &value, bool mono) {
            font(9, true);
            p.drawText(margin, y, label.toUpper());
            y += 20;
            const int h = font(14, false, mono);
            y += h;
            p.drawText(margin, y, value);
            y += 70;
        };
        field(tr("Email"), kit.value("email").toString(), false);
        field(tr("Server"), kit.value("server_url").toString(), false);
        field(tr("Secret Key"), kit.value("secret_key").toString(), true);

        font(9, true);
        p.drawText(margin, y, tr("Master password").toUpper());
        y += 30;
        p.drawRect(margin, y, w - 2 * margin, 140);
        y += 220;

        font(9, true);
        p.drawText(margin, y, tr("Server fingerprint").toUpper());
        y += 20;
        const int fh = font(10, false, true);
        y += fh;
        p.drawText(margin, y, kit.value("server_fingerprint").toString());
        y += 30;
        font(9);
        p.drawText(QRect(margin, y, w - 2 * margin, 200), Qt::TextWordWrap,
                   tr("When you sign in on a new device, check that it shows this same fingerprint. A different one "
                      "means you are not talking to your server."));
        y += 240;

        QSvgRenderer qr(qrSvg);
        const int side = 700;
        if (qr.isValid())
            qr.render(&p, QRectF(margin, y, side, side));
        font(9);
        p.drawText(QRect(margin + side + 60, y, w - 2 * margin - side - 60, side), Qt::TextWordWrap | Qt::AlignVCenter,
                   tr("Scan this code on a new device to fill in the email, server and Secret Key. You will still "
                      "need your master password."));
        p.end();
    }
    QFile::remove(path);
    if (!QFile::rename(tmp, path)) {
        QFile::remove(tmp);
        if (error)
            *error = tr("Could not save the PDF at %1.").arg(path);
        return false;
    }
    return true;
}
