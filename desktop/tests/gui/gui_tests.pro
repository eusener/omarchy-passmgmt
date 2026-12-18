QT += core gui widgets qml quick quickcontrols2 testlib dbus svg
CONFIG += c++17 testcase
TARGET = gui_tests
TEMPLATE = app

INCLUDEPATH += ../../src ..

HEADERS += ../../src/appearance.h ../fakedaemon.h ../fakepicker.h ../../src/backend.h ../../src/daemonclient.h ../../src/filepicker.h ../../src/kitwriter.h \
    ../../src/theme.h ../../src/translator.h ../../src/tray.h
SOURCES += gui_tests.cpp ../../src/appearance.cpp ../../src/backend.cpp ../../src/daemonclient.cpp ../../src/kitwriter.cpp \
    ../../src/theme.cpp ../../src/translator.cpp ../../src/tray.cpp
RESOURCES += ../../src/resources.qrc
