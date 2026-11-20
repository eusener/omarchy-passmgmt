import QtQuick
import QtQuick.Templates as T
import "."

T.MenuSeparator {
    implicitWidth: 180
    implicitHeight: 9
    padding: 4
    contentItem: Rectangle {
        implicitHeight: 1
        color: Style.line
    }
}
