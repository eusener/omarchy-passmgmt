#pragma once

#include <QObject>
#include <QString>
#include <QTimer>

// Where the quick access and the daemon's requests appear: a panel that comes
// down from the bar needs a compositor with zwlr_layer_shell_v1.
enum class Surface { Window, Panel, Modal };

// `noPanel`: OMAPASSWD_NO_PANEL=1. `prompt`: a `--prompt <id>` request, which
// falls back to a small modal; the quick access falls back to a plain window.
Surface chooseSurface(const QString &platform, bool layerShell, bool noPanel, bool prompt);

// Asks the compositor, once. False outside Wayland or if the question fails.
bool layerShellAvailable();

// Keyboard of the unlock panel: exclusive while it opens, so the field gets
// the focus, and on demand right after, because on Hyprland an exclusive layer
// also takes the clicks meant for every other window.
class KeyboardCycle : public QObject {
    Q_OBJECT

public:
    static constexpr int SettleMs = 300;
    static constexpr int GiveUpMs = 1000;

    explicit KeyboardCycle(QObject *parent = nullptr);

    bool exclusive() const { return m_exclusive; }
    // The panel opened, or was asked for again. `active`: it has the focus now.
    void begin(bool active);
    void activated();

signals:
    void exclusiveChanged();

private:
    void setExclusive(bool exclusive);

    QTimer m_timer;
    bool m_exclusive = false;
    bool m_settling = false;
};
