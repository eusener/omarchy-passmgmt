import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "ui"

// Um cofre: nome, membros e permissões, e o compartilhamento. Antes de
// entregar a chave a uma conta nova, o usuário confere a impressão digital
// dela com a própria pessoa, por outro meio, como no SSH.
Flickable {
    id: root
    SmoothWheel { flickable: root }
    property string vaultId
    readonly property var vault: backend.vaultById(vaultId)
    readonly property var m: backend.members.vault_id === vaultId ? backend.members : ({})
    readonly property bool canManage: m.can_manage === true
    // Conta à espera de conferência: e-mail e impressão digital.
    property string confirmEmail: ""
    property string confirmFingerprint: ""
    property string keyChanged: ""

    contentHeight: column.implicitHeight + 64
    clip: true

    function permissionName(p) {
        return p === "manage" ? qsTr("Manage") : p === "write" ? qsTr("Read and write") : qsTr("Read only")
    }
    readonly property var permissions: ["read", "write", "manage"]

    function share(fingerprint) {
        keyChanged = ""
        backend.shareVault(vaultId, email.text.trim(), permissions[permission.currentIndex], fingerprint)
    }

    onVaultIdChanged: { confirmEmail = ""; keyChanged = ""; backend.loadMembers(vaultId) }
    Component.onCompleted: backend.loadMembers(vaultId)

    Connections {
        target: backend
        function onShareNeedsConfirmation(mail, fp) { root.confirmEmail = mail; root.confirmFingerprint = fp }
        function onShared(mail) {
            root.confirmEmail = ""
            email.text = ""
            toast.show(qsTr("Shared with %1").arg(mail))
        }
        function onShareFailed(message, changed) {
            root.confirmEmail = ""
            if (changed) root.keyChanged = message
            else toast.show(message, true)
        }
    }

    ColumnLayout {
        id: column
        x: 32
        y: 24
        width: Math.min(root.width - 64, 720)
        spacing: 8

        RowLayout {
            Layout.fillWidth: true
            Layout.bottomMargin: 8
            Text {
                visible: !nameField.visible
                text: root.vault.name || ""
                font.pixelSize: Style.size.page
                font.weight: Font.DemiBold
                color: Style.text
                elide: Text.ElideRight
                Layout.fillWidth: true
            }
            GTextField {
                id: nameField
                visible: false
                font.pixelSize: Style.size.heading
                Layout.fillWidth: true
                onAccepted: { backend.renameVault(root.vaultId, text); visible = false }
                Keys.onEscapePressed: visible = false
            }
            GButton {
                visible: root.canManage && !nameField.visible
                text: qsTr("Rename")
                flat: true
                onClicked: { nameField.text = root.vault.name; nameField.visible = true; nameField.forceActiveFocus() }
            }
        }

        // Promoções neste cofre, em destaque.
        Repeater {
            model: (root.m.promotions || []).filter(p => !p.dismissed)
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: promo.implicitHeight + 16
                radius: Style.radius.row
                color: Style.withAlpha(Style.warn, 0.14)
                Label {
                    id: promo
                    anchors.fill: parent
                    anchors.margins: 8
                    wrapMode: Text.Wrap
                    color: Style.warn
                    text: modelData.you
                        ? qsTr("You became a manager of this vault because the previous manager's account was deleted. Its key was rotated.")
                        : qsTr("%1 became a manager of this vault because the previous manager's account was deleted. If that's not right, tell whoever runs your server.").arg(modelData.email)
                }
            }
        }

        SectionTitle { text: qsTr("Members") }
        Repeater {
            model: root.m.members || []
            RowLayout {
                objectName: "member_" + modelData.email
                Layout.fillWidth: true
                spacing: 12
                Avatar { itemId: modelData.account_id || modelData.email; title: modelData.email; size: 32; radius: 16 }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2
                    Label {
                        text: modelData.email + (modelData.you ? "  " + qsTr("(you)") : "")
                        elide: Text.ElideRight
                        Layout.fillWidth: true
                    }
                    Label {
                        text: modelData.creator ? qsTr("Owner") : ""
                        visible: text !== ""
                        opacity: 0.6
                        font.pixelSize: Style.size.small
                    }
                }
                GComboBox {
                    visible: root.canManage && !modelData.you
                    model: root.permissions.map(p => root.permissionName(p))
                    currentIndex: root.permissions.indexOf(modelData.permission)
                    implicitWidth: 180
                    onActivated: i => backend.setMemberPermission(root.vaultId, modelData.account_id, root.permissions[i])
                }
                Label {
                    visible: !root.canManage || modelData.you
                    text: root.permissionName(modelData.permission)
                    opacity: 0.8
                }
                IconButton {
                    visible: root.canManage && !modelData.you
                    iconName: "x"
                    text: qsTr("Remove from the vault")
                    onClicked: { removeDialog.target = modelData; removeDialog.open() }
                }
            }
        }

        SectionTitle { text: qsTr("Share"); visible: root.canManage }
        Label {
            visible: !root.canManage && root.m.members !== undefined
            text: qsTr("Only managers can invite people or change permissions.")
            opacity: 0.6
            wrapMode: Text.Wrap
            Layout.fillWidth: true
        }
        RowLayout {
            visible: root.canManage && root.confirmEmail === ""
            Layout.fillWidth: true
            GTextField {
                id: email
                objectName: "shareEmail"
                placeholderText: qsTr("Email of an account on your server")
                inputMethodHints: Qt.ImhEmailCharactersOnly
                Layout.fillWidth: true
                onAccepted: if (text.trim() !== "") root.share("")
            }
            GComboBox {
                id: permission
                model: root.permissions.map(p => root.permissionName(p))
                currentIndex: 1
                implicitWidth: 180
            }
            GButton {
                objectName: "shareButton"
                text: qsTr("Share")
                highlighted: true
                enabled: email.text.trim() !== "" && !backend.busy
                onClicked: root.share("")
            }
        }

        // Conferência da impressão digital da conta convidada.
        Rectangle {
            objectName: "shareConfirm"
            visible: root.confirmEmail !== ""
            Layout.fillWidth: true
            implicitHeight: confirmColumn.implicitHeight + 24
            radius: Style.radius.row
            color: Style.surface
            border.color: Style.accent
            ColumnLayout {
                id: confirmColumn
                anchors.fill: parent
                anchors.margins: 12
                Label { text: qsTr("Check %1's fingerprint").arg(root.confirmEmail); font.bold: true }
                Label {
                    text: qsTr("Ask them to open Settings › Sharing and read their fingerprint to you, in person or on a call. Share only if it matches.")
                    wrapMode: Text.Wrap
                    Layout.fillWidth: true
                    opacity: 0.8
                }
                Label {
                    text: root.confirmFingerprint
                    font.family: Style.mono
                    font.pixelSize: Style.size.strong
                    color: Style.accent
                    wrapMode: Text.WrapAnywhere
                    Layout.fillWidth: true
                }
                RowLayout {
                    Layout.fillWidth: true
                    GButton { text: qsTr("Cancel"); flat: true; onClicked: root.confirmEmail = "" }
                    Item { Layout.fillWidth: true }
                    GButton {
                        objectName: "shareMatch"
                        text: qsTr("They match, share")
                        highlighted: true
                        enabled: !backend.busy
                        onClicked: root.share(root.confirmFingerprint)
                    }
                }
            }
        }

        // A chave de uma conta já conferida mudou: pode ser ataque.
        Rectangle {
            objectName: "shareKeyChanged"
            visible: root.keyChanged !== ""
            Layout.fillWidth: true
            implicitHeight: changedText.implicitHeight + 24
            radius: Style.radius.row
            color: Style.withAlpha(Style.danger, 0.14)
            border.color: Style.danger
            Label {
                id: changedText
                anchors.fill: parent
                anchors.margins: 12
                wrapMode: Text.Wrap
                color: Style.danger
                text: qsTr("Sharing stopped: the server presented a different key for this person. Their account may have been reset, or someone may be trying to intercept the vault. Confirm with them before trying again.") + "\n\n" + root.keyChanged
            }
        }
    }

    ThemedDialog {
        id: removeDialog
        property var target: ({})
        title: qsTr("Remove %1?").arg(target.email || "")
        ColumnLayout {
            width: removeDialog.availableWidth
            Label {
                text: qsTr("They stop receiving this vault, and the vault gets a new key so nothing added from now on can be read with the old one. What they already saw may still be on their devices.")
                wrapMode: Text.Wrap
                Layout.fillWidth: true
            }
        }
        standardButtons: Dialog.Cancel | Dialog.Ok
        onAccepted: backend.removeMember(root.vaultId, target.account_id)
    }

    component SectionTitle: Text {
        Layout.topMargin: 24
        Layout.bottomMargin: 2
        font.pixelSize: Style.size.caption
        font.weight: Font.Medium
        font.letterSpacing: Style.captionSpacing
        font.capitalization: Font.AllUppercase
        color: Style.faint
    }
}
