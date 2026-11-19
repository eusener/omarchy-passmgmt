import QtQuick
import QtQuick.Layouts
import "."
import "Formats.js" as F

// O cartão desenhado no topo do detalhe: proporção ISO 7810 (85,6 × 54 mm),
// a cor do avatar do item, a bandeira por extenso (sem logotipos de marca),
// "•••• 1234", o nome e a validade. Nunca mostra o número completo.
Item {
    id: root
    property string itemId
    property string holder
    property string last4
    property string brand
    property string expiry   // MM/AAAA
    property string kind     // credit, debit, multiple
    property string issuer
    property bool expired: F.expiryExpired(expiry, F.today())
    readonly property color base: Style.avatarColor(itemId)

    implicitWidth: 320
    implicitHeight: Math.round(width * 54 / 85.6)
    Layout.maximumWidth: 360
    Layout.fillWidth: true
    Accessible.role: Accessible.Graphic
    Accessible.name: [F.brandName(brand), last4 !== "" ? "•••• " + last4 : "", holder].filter(s => s !== "").join(", ")

    Rectangle {
        id: face
        anchors.fill: parent
        radius: Math.round(root.width * 0.045)
        gradient: Gradient {
            orientation: Gradient.Horizontal
            GradientStop { position: 0; color: Qt.lighter(root.base, 1.08) }
            GradientStop { position: 1; color: Qt.darker(root.base, 1.35) }
        }
        border.width: 1
        border.color: Qt.rgba(1, 1, 1, 0.18)
        opacity: root.expired ? 0.7 : 1

        // Luz de 1 px no topo, como o resto do vidro.
        Rectangle {
            x: face.radius; y: 1; height: 1
            width: parent.width - 2 * face.radius
            color: Qt.rgba(1, 1, 1, 0.35)
        }

        readonly property real pad: root.width * 0.07
        readonly property color ink: Style.avatarFg

        Text {
            objectName: "previewIssuer"
            x: face.pad; y: face.pad
            width: parent.width * 0.55
            text: root.issuer !== "" ? root.issuer : ({ credit: qsTr("Credit"), debit: qsTr("Debit"), multiple: qsTr("Credit and debit") })[root.kind] || ""
            font.pixelSize: Math.max(11, root.width * 0.045)
            font.weight: Font.DemiBold
            color: face.ink
            opacity: 0.85
            elide: Text.ElideRight
        }
        Text {
            objectName: "previewBrand"
            anchors.right: parent.right; anchors.rightMargin: face.pad
            y: face.pad - 2
            text: F.brandName(root.brand)
            font.pixelSize: Math.max(13, root.width * 0.065)
            font.weight: Font.Bold
            font.italic: true
            color: face.ink
        }
        // Chip.
        Rectangle {
            x: face.pad
            y: parent.height * 0.36
            width: root.width * 0.13; height: width * 0.76
            radius: width * 0.15
            gradient: Gradient {
                GradientStop { position: 0; color: Qt.rgba(1, 1, 1, 0.55) }
                GradientStop { position: 1; color: Qt.rgba(1, 1, 1, 0.25) }
            }
            border.width: 1
            border.color: Qt.rgba(0, 0, 0, 0.15)
        }
        Text {
            objectName: "previewNumber"
            x: face.pad
            y: parent.height * 0.58
            text: "••••  ••••  ••••  " + (root.last4 !== "" ? root.last4 : "••••")
            font.family: Style.mono
            font.pixelSize: Math.max(13, root.width * 0.058)
            font.letterSpacing: 1
            color: face.ink
        }
        RowLayout {
            x: face.pad
            width: parent.width - 2 * face.pad
            anchors.bottom: parent.bottom; anchors.bottomMargin: face.pad * 0.8
            spacing: 12
            Text {
                objectName: "previewHolder"
                text: root.holder.toUpperCase()
                font.pixelSize: Math.max(11, root.width * 0.042)
                font.letterSpacing: 0.8
                color: face.ink
                elide: Text.ElideRight
                Layout.fillWidth: true
            }
            Text {
                objectName: "previewExpiry"
                visible: root.expiry !== ""
                text: F.expiryDisplay(root.expiry)
                font.family: Style.mono
                font.pixelSize: Math.max(11, root.width * 0.045)
                color: face.ink
            }
        }
    }

    // Vencido: etiqueta sobre o canto, legível em qualquer cor de cartão.
    Rectangle {
        objectName: "previewExpired"
        visible: root.expired
        anchors.right: parent.right; anchors.rightMargin: face.pad
        anchors.top: parent.top; anchors.topMargin: parent.height * 0.36
        implicitWidth: expiredText.implicitWidth + 16
        implicitHeight: 22
        radius: 11
        color: Style.danger
        Text {
            id: expiredText
            anchors.centerIn: parent
            text: qsTr("Expired")
            font.pixelSize: Style.size.caption
            font.weight: Font.DemiBold
            color: Style.accentFg
        }
    }
}
