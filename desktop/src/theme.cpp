// Theme watching follows Omacut (MIT, David Heinemeier Hansson).
#include "theme.h"

#include <QColor>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QImage>
#include <QImageReader>
#include <QJsonDocument>
#include <QJsonObject>
#include <QRegularExpression>
#include <QStandardPaths>
#include <algorithm>
#include <cmath>
#include <vector>

namespace {

double linear(double v) { return v <= .04045 ? v / 12.92 : std::pow((v + .055) / 1.055, 2.4); }

double relativeLuminance(const QColor &c) {
    return .2126 * linear(c.redF()) + .7152 * linear(c.greenF()) + .0722 * linear(c.blueF());
}

} // namespace

Theme::Theme(const QString &directory, QObject *parent, const QString &hyprctl)
    : QObject(parent),
      m_directory(directory.isEmpty() ? QDir::homePath() + "/.local/state/omarchy/current" : directory),
      m_palette(defaultPalette()) {
    m_debounce.setSingleShot(true);
    m_debounce.setInterval(80);
    connect(&m_watcher, &QFileSystemWatcher::directoryChanged, this, [this] { m_debounce.start(); });
    connect(&m_watcher, &QFileSystemWatcher::fileChanged, this, [this] { m_debounce.start(); });
    connect(&m_debounce, &QTimer::timeout, this, &Theme::reload);

    // Corners and blur follow Hyprland's effective settings, which themes and
    // personal overrides can both set, so ask hyprctl rather than reading its
    // config. Without Hyprland the corners stay sharp, like Omarchy's default,
    // and there is no blur behind the window.
    m_hyprctl = !hyprctl.isEmpty() ? hyprctl
              : directory.isEmpty() && !qEnvironmentVariableIsEmpty("HYPRLAND_INSTANCE_SIGNATURE")
                  ? QStandardPaths::findExecutable("hyprctl") : QString();
    m_compositorTimeout.setSingleShot(true);
    m_compositorTimeout.setInterval(500);
    connect(&m_compositorTimeout, &QTimer::timeout, &m_compositorProcess, &QProcess::kill);
    connect(&m_compositorProcess, &QProcess::errorOccurred, this, [this] {
        m_compositorTimeout.stop();
        setReady();
    });
    connect(&m_compositorProcess, &QProcess::finished, this, [this](int code, QProcess::ExitStatus status) {
        m_compositorTimeout.stop();
        if (code == 0 && status == QProcess::NormalExit)
            applyCompositor(m_compositorProcess.readAllStandardOutput());
        setReady();
    });
    m_compositorPoll.setInterval(1000);
    connect(&m_compositorPoll, &QTimer::timeout, this, &Theme::refreshCompositor);
    if (!m_hyprctl.isEmpty())
        m_compositorPoll.start();
    else
        m_ready = true;
    reload();
}

Theme::~Theme() {
    if (m_compositorProcess.state() != QProcess::NotRunning) {
        m_compositorProcess.kill();
        m_compositorProcess.waitForFinished(1000);
    }
}

QVariantMap Theme::defaultPalette() {
    return {
        {"accent", "#a4a7ff"},           {"selection", "#393a62"},         {"muted", "#523f69"},
        {"background", "#29122a"},       {"dark_background", "#1c071e"},   {"darker_background", "#130114"},
        {"lighter_background", "#391f3b"}, {"foreground", "#dad4e4"},      {"dark_foreground", "#978da4"},
        {"light_foreground", "#e4deee"}, {"bright_foreground", "#eee8f8"}, {"red", "#de92d8"},
        {"yellow", "#f7917f"},           {"orange", "#f28dad"},            {"green", "#c4b347"},
        {"cyan", "#52cb9d"},             {"blue", "#32c3ea"},              {"magenta", "#85b1ff"},
        {"brown", "#794757"},            {"bright_red", "#f9abf3"},        {"bright_yellow", "#ffb5a8"},
        {"bright_green", "#decd62"},     {"bright_cyan", "#6fe5b6"},       {"bright_blue", "#69dcff"},
        {"bright_magenta", "#aeccff"},
    };
}

QVariantMap Theme::readPalette(const QString &path, bool *dark, bool *hasMode) {
    QVariantMap colors;
    if (hasMode)
        *hasMode = false;
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly))
        return colors;
    const QRegularExpression colorLine(R"re(^\s*([a-z_]+)\s*=\s*["'](#[0-9a-fA-F]{6})["'])re");
    const QRegularExpression modeLine(R"re(^\s*mode\s*=\s*["'](light|dark)["'])re");
    const auto defaults = defaultPalette();
    for (const auto &line : QString::fromUtf8(file.readAll()).split('\n')) {
        const auto mode = modeLine.match(line);
        if (mode.hasMatch()) {
            if (dark)
                *dark = mode.captured(1) == "dark";
            if (hasMode)
                *hasMode = true;
            continue;
        }
        const auto color = colorLine.match(line);
        // Only the palette keys; the legacy ANSI block (color0…) is ignored.
        if (color.hasMatch() && defaults.contains(color.captured(1)) && !colors.contains(color.captured(1)))
            colors.insert(color.captured(1), color.captured(2).toLower());
    }
    return colors;
}

QString Theme::readAccent(const QString &path) {
    return readPalette(path).value("accent", defaultPalette().value("accent")).toString();
}

// Black or white, whichever reads on the accent (WCAG relative luminance).
QString Theme::accentForeground() const {
    return relativeLuminance(QColor(accent())) > .179 ? "black" : "white";
}

double Theme::luminanceOf(const QString &imagePath) {
    QImageReader reader(imagePath);
    reader.setAutoTransform(true);
    const QSize full = reader.size();
    if (full.isValid())
        reader.setScaledSize(QSize(64, 36)); // JPEG decodes straight at this size
    QImage image = reader.read();
    if (image.isNull())
        return -1;
    image = image.scaled(64, 36, Qt::IgnoreAspectRatio, Qt::SmoothTransformation).convertToFormat(QImage::Format_RGB32);
    std::vector<double> values;
    values.reserve(64 * 36);
    for (int y = 0; y < image.height(); ++y)
        for (int x = 0; x < image.width(); ++x)
            values.push_back(relativeLuminance(QColor(image.pixel(x, y))));
    std::sort(values.begin(), values.end());
    return values[std::min(values.size() - 1, size_t(std::ceil(values.size() * .95)) - 1)];
}

void Theme::refreshCompositor() {
    if (m_hyprctl.isEmpty() || m_compositorProcess.state() != QProcess::NotRunning)
        return;
    m_compositorProcess.start(m_hyprctl, {"-j", "--batch", "getoption decoration:rounding; getoption decoration:blur:enabled; "
                                                  "getoption animations:enabled"});
    m_compositorTimeout.start();
}

// hyprctl --batch prints one JSON object per command, separated by blank lines.
void Theme::applyCompositor(const QByteArray &output) {
    int radius = m_radius;
    bool blur = m_blur;
    bool animations = m_animations;
    int depth = 0, start = -1;
    for (int i = 0; i < output.size(); ++i) {
        if (output[i] == '{' && depth++ == 0)
            start = i;
        else if (output[i] == '}' && depth > 0 && --depth == 0 && start >= 0) {
            const auto object = QJsonDocument::fromJson(output.mid(start, i - start + 1)).object();
            const QString option = object.value("option").toString();
            if (option == "animations:enabled")
                animations = object.value("bool").toBool(object.value("int").toInt(1) != 0);
            else if (option == "decoration:blur:enabled" || (option.isEmpty() && object.contains("bool")))
                blur = object.value("bool").toBool(object.value("int").toInt() != 0);
            else if ((option.isEmpty() || option == "decoration:rounding") && object.value("int").toInt(-1) >= 0)
                radius = object.value("int").toInt();
        }
    }
    if (radius != m_radius || blur != m_blur || animations != m_animations) {
        m_animations = animations;
        m_radius = radius;
        m_blur = blur;
        emit changed();
    }
}

void Theme::setReady() {
    if (m_ready)
        return;
    m_ready = true;
    emit becameReady();
}

void Theme::refreshWallpaper() {
    const QFileInfo info(m_directory + "/background");
    const QString key = info.exists() ? info.canonicalFilePath() + '@' + QString::number(info.lastModified().toMSecsSinceEpoch()) : QString();
    if (key == m_wallpaperKey)
        return;
    m_wallpaperKey = key;
    const double luminance = key.isEmpty() ? -1 : luminanceOf(info.canonicalFilePath());
    if (!qFuzzyCompare(luminance + 2, m_wallpaperLuminance + 2)) {
        m_wallpaperLuminance = luminance;
        emit changed();
    }
}

void Theme::reload() {
    refreshCompositor();
    const auto paths = m_watcher.files() + m_watcher.directories();
    if (!paths.isEmpty())
        m_watcher.removePaths(paths);

    // A theme switch replaces symlinks and files, so watch the parents too and
    // re-arm after every change. Watching the nearest existing ancestor means
    // installing Omarchy later works without restarting the app.
    QString ancestor = m_directory;
    while (!QFileInfo::exists(ancestor) && ancestor != "/")
        ancestor = QFileInfo(ancestor).absolutePath();
    QStringList candidates{ancestor, QFileInfo(ancestor).absolutePath(), m_directory,
                           m_directory + "/theme", m_directory + "/theme/colors.toml"};
    candidates.removeDuplicates();
    for (const auto &path : candidates)
        if (QFileInfo::exists(path))
            m_watcher.addPath(path);

    bool dark = true, hasMode = false;
    const auto read = readPalette(m_directory + "/theme/colors.toml", &dark, &hasMode);
    QVariantMap palette = defaultPalette();
    for (auto it = read.cbegin(); it != read.cend(); ++it)
        palette.insert(it.key(), it.value());
    // Without a mode line, a light background means a light theme.
    if (!hasMode && read.contains("background"))
        dark = relativeLuminance(QColor(read.value("background").toString())) < .4;
    if (palette != m_palette || dark != m_dark) {
        m_palette = palette;
        m_dark = dark;
        emit changed();
    }
    refreshWallpaper();
}
