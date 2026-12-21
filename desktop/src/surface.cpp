#include "surface.h"

#include <QGuiApplication>
#include <QtGui/qguiapplication_platform.h>

#include <cstring>
#include <wayland-client.h>

Surface chooseSurface(const QString &platform, bool layerShell, bool noPanel, bool prompt) {
    if (platform == QLatin1String("wayland") && layerShell && !noPanel)
        return Surface::Panel;
    return prompt ? Surface::Modal : Surface::Window;
}

bool layerShellAvailable() {
    auto *app = qGuiApp ? qGuiApp->nativeInterface<QNativeInterface::QWaylandApplication>() : nullptr;
    wl_display *display = app ? app->display() : nullptr;
    if (!display)
        return false;
    // A queue of our own: Qt's events stay for Qt to dispatch.
    wl_event_queue *queue = wl_display_create_queue(display);
    if (!queue)
        return false;
    bool found = false;
    if (auto *wrapper = static_cast<wl_display *>(wl_proxy_create_wrapper(display))) {
        wl_proxy_set_queue(reinterpret_cast<wl_proxy *>(wrapper), queue);
        wl_registry *registry = wl_display_get_registry(wrapper);
        wl_proxy_wrapper_destroy(wrapper);
        if (registry) {
            static const wl_registry_listener listener = {
                [](void *data, wl_registry *, uint32_t, const char *interface, uint32_t) {
                    if (std::strcmp(interface, "zwlr_layer_shell_v1") == 0)
                        *static_cast<bool *>(data) = true;
                },
                [](void *, wl_registry *, uint32_t) {},
            };
            wl_registry_add_listener(registry, &listener, &found);
            if (wl_display_roundtrip_queue(display, queue) < 0)
                found = false;
            wl_registry_destroy(registry);
        }
    }
    wl_event_queue_destroy(queue);
    return found;
}

KeyboardCycle::KeyboardCycle(QObject *parent) : QObject(parent) {
    m_timer.setSingleShot(true);
    connect(&m_timer, &QTimer::timeout, this, [this] { setExclusive(false); });
}

void KeyboardCycle::begin(bool active) {
    m_settling = false;
    setExclusive(true);
    // Never activated: let go anyway, and a click on the field focuses it.
    m_timer.start(GiveUpMs);
    if (active)
        activated();
}

void KeyboardCycle::activated() {
    if (!m_exclusive || m_settling)
        return;
    m_settling = true;
    m_timer.start(SettleMs);
}

void KeyboardCycle::setExclusive(bool exclusive) {
    if (m_exclusive == exclusive)
        return;
    m_exclusive = exclusive;
    emit exclusiveChanged();
}
