QT += core gui widgets qml quick quickcontrols2 dbus svg

CONFIG += c++17 release
TARGET = omapasswd-gui
TEMPLATE = app

# A versão do app é a do VERSION na raiz do repositório.
OMAPASSWD_VERSION = $$cat($$PWD/../VERSION)
DEFINES += OMAPASSWD_VERSION=\\\"$$OMAPASSWD_VERSION\\\"

HEADERS += \
    src/appearance.h \
    src/backend.h \
    src/daemonclient.h \
    src/filepicker.h \
    src/kitwriter.h \
    src/portalfilepicker.h \
    src/singleinstance.h \
    src/surface.h \
    src/theme.h \
    src/translator.h \
    src/tray.h

SOURCES += \
    src/main.cpp \
    src/appearance.cpp \
    src/backend.cpp \
    src/daemonclient.cpp \
    src/kitwriter.cpp \
    src/portalfilepicker.cpp \
    src/singleinstance.cpp \
    src/surface.cpp \
    src/theme.cpp \
    src/translator.cpp \
    src/tray.cpp

RESOURCES += src/resources.qrc

# Acesso rápido e pedidos como superfície layer-shell (pacote layer-shell-qt).
# A wayland-client diz se o compositor aceita esse tipo de superfície.
LIBS += -lLayerShellQtInterface -lwayland-client
