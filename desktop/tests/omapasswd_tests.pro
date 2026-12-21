QT += core gui widgets quick quickcontrols2 testlib dbus svg
CONFIG += c++17 testcase
TARGET = omapasswd_tests
TEMPLATE = app

INCLUDEPATH += ../src

HEADERS += fakedaemon.h ../src/backend.h ../src/daemonclient.h ../src/filepicker.h ../src/kitwriter.h ../src/theme.h ../src/translator.h ../src/singleinstance.h ../src/surface.h ../src/tray.h
SOURCES += omapasswd_tests.cpp ../src/backend.cpp ../src/daemonclient.cpp ../src/kitwriter.cpp ../src/theme.cpp ../src/translator.cpp ../src/singleinstance.cpp ../src/surface.cpp ../src/tray.cpp
RESOURCES += ../src/resources.qrc
LIBS += -lwayland-client
