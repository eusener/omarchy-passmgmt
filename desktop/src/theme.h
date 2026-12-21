#pragma once

#include <QDateTime>
#include <QFileSystemWatcher>
#include <QObject>
#include <QProcess>
#include <QTimer>
#include <QVariantMap>

// Segue o tema do Omarchy: a paleta do colors.toml (com o modo claro ou
// escuro), o arredondamento e o blur do Hyprland, e a luminância do papel de
// parede atual, que define a opacidade mínima do vidro.
class Theme : public QObject {
    Q_OBJECT
    Q_PROPERTY(QString accent READ accent NOTIFY changed)
    Q_PROPERTY(QString accentForeground READ accentForeground NOTIFY changed)
    Q_PROPERTY(int radius READ radius NOTIFY changed)
    Q_PROPERTY(QVariantMap palette READ palette NOTIFY changed)
    Q_PROPERTY(bool dark READ dark NOTIFY changed)
    Q_PROPERTY(bool blur READ blur NOTIFY changed)
    Q_PROPERTY(bool animations READ animations NOTIFY changed)
    Q_PROPERTY(bool hyprland READ hyprland CONSTANT)
    Q_PROPERTY(double wallpaperLuminance READ wallpaperLuminance NOTIFY changed)

public:
    explicit Theme(const QString &currentDirectory = {}, QObject *parent = nullptr, const QString &hyprctl = {});
    ~Theme() override;

    QString accent() const { return m_palette.value("accent").toString(); }
    QString accentForeground() const;
    int radius() const { return m_radius; }
    QVariantMap palette() const { return m_palette; }
    bool dark() const { return m_dark; }
    bool blur() const { return m_blur; }
    // `omarchy toggle animations` turns Hyprland's animations off.
    bool animations() const { return m_animations; }
    // Hyprland's settings are known (or there is no Hyprland to ask).
    bool ready() const { return m_ready; }
    bool hyprland() const { return !m_hyprctl.isEmpty(); }
    // Percentil 95 da luminância relativa (0 a 1) do papel de parede, ou -1
    // quando não há papel de parede legível.
    double wallpaperLuminance() const { return m_wallpaperLuminance; }

    // Paleta escura padrão (o tema roxo do Omarchy usado nos mockups).
    static QVariantMap defaultPalette();
    // Lê as cores e o modo de um colors.toml. Chaves ausentes ficam de fora.
    static QVariantMap readPalette(const QString &path, bool *dark = nullptr, bool *hasMode = nullptr);
    static QString readAccent(const QString &path);
    static double luminanceOf(const QString &imagePath);

signals:
    void changed();
    void becameReady();

private:
    void reload();
    void refreshCompositor();
    void applyCompositor(const QByteArray &output);
    void setReady();
    void refreshWallpaper();

    QString m_directory;
    QVariantMap m_palette;
    bool m_dark = true;
    QFileSystemWatcher m_watcher;
    QTimer m_debounce;
    QString m_hyprctl;
    int m_radius = 0;
    bool m_blur = false;
    bool m_animations = true;
    bool m_ready = false;
    double m_wallpaperLuminance = -1;
    QString m_wallpaperKey;
    QProcess m_compositorProcess;
    QTimer m_compositorPoll, m_compositorTimeout;
};
