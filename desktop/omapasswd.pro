QT += core gui qml quick quickcontrols2 dbus svg

CONFIG += c++17 release
TARGET = omapasswd-gui
TEMPLATE = app

HEADERS += \
    src/appearance.h \
    src/backend.h \
    src/daemonclient.h \
    src/filepicker.h \
    src/kitwriter.h \
    src/portalfilepicker.h \
    src/theme.h \
    src/translator.h

SOURCES += \
    src/main.cpp \
    src/appearance.cpp \
    src/backend.cpp \
    src/daemonclient.cpp \
    src/kitwriter.cpp \
    src/portalfilepicker.cpp \
    src/theme.cpp \
    src/translator.cpp

RESOURCES += src/resources.qrc
