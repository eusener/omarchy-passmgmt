import QtQuick
import QtQuick.Layouts
import "."

// "Ctrl C senha": o atalho e o que ele faz, para rodapés.
RowLayout {
    property alias keys: kbd.text
    property alias text: label.text
    spacing: 6
    Kbd { id: kbd }
    Text {
        id: label
        font.pixelSize: Style.size.small
        color: Style.muted
    }
}
