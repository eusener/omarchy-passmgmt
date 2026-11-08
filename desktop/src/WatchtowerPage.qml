import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Material
import QtQuick.Layouts

// Watchtower: senhas vazadas, reutilizadas e fracas, e logins sem 2FA, com
// atalho para corrigir cada item. A análise é local; só a checagem de
// vazamentos consulta a rede, com o prefixo de 5 caracteres do hash.
Flickable {
    id: root
    objectName: "watchtowerPage"
    contentHeight: column.implicitHeight + 64
    clip: true
    Material.roundedScale: theme.radius

    // Abrir o item para edição (a VaultView troca de página).
    signal fixItem(string vaultId, string itemId)

    readonly property var w: backend.watchtower
    readonly property var breached: w.breached || []
    readonly property var reused: w.reused || []
    readonly property var weak: w.weak || []
    readonly property var no2fa: w.no_2fa || []
    readonly property var ignored: w.ignored || []
    readonly property int reusedCount: reused.reduce((n, g) => n + (g.items || []).length, 0)
    readonly property bool clean: w.loaded === true && !w.error && breached.length + reusedCount + weak.length + no2fa.length === 0
    property bool showIgnored: false

    Component.onCompleted: backend.loadWatchtower()

    function strengthText(s) { return s === 0 ? qsTr("Very weak") : qsTr("Weak") }

    // Uma linha de item: título, usuário e cofre, o detalhe do problema e as ações.
    component IssueRow: Rectangle {
        id: row
        required property var item
        property string detail: ""
        property string section: ""
        property bool isIgnored: false
        // Componentes inline não enxergam os ids do arquivo: quem usa a linha
        // trata o "Corrigir".
        signal fix()
        Layout.fillWidth: true
        implicitHeight: rowLine.implicitHeight + 16
        radius: Math.min(8, theme.radius)
        color: "#18181c"
        RowLayout {
            id: rowLine
            anchors.fill: parent
            anchors.margins: 8
            anchors.leftMargin: 12
            spacing: 8
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2
                Label { text: row.item.title; elide: Text.ElideRight; Layout.fillWidth: true }
                Label {
                    text: [row.item.username, row.item.vault].filter(x => !!x).join(" · ")
                    opacity: 0.6
                    font.pixelSize: 12
                    elide: Text.ElideRight
                    Layout.fillWidth: true
                }
                Label {
                    visible: row.detail !== ""
                    text: row.detail
                    color: "#d9a441"
                    font.pixelSize: 12
                    wrapMode: Text.Wrap
                    Layout.fillWidth: true
                }
            }
            Button {
                objectName: "watchtowerFix_" + row.section + "_" + row.item.id
                visible: !row.isIgnored
                text: qsTr("Fix")
                highlighted: true
                flat: true
                onClicked: row.fix()
            }
            Button {
                objectName: (row.isIgnored ? "watchtowerUnignore_" : "watchtowerIgnore_") + row.section + "_" + row.item.id
                text: row.isIgnored ? qsTr("Show again") : qsTr("Ignore")
                flat: true
                onClicked: backend.ignoreInWatchtower(row.item.vault_id, row.item.id, !row.isIgnored)
                ToolTip.visible: hovered && !row.isIgnored
                ToolTip.text: qsTr("Hide this item's alerts until its password changes.")
            }
        }
    }

    component SectionTitle: Label {
        Layout.topMargin: 16
        font.bold: true
        font.pixelSize: 15
    }

    ColumnLayout {
        id: column
        x: 32
        y: 24
        width: Math.min(root.width - 64, 760)
        spacing: 8

        Label { text: qsTr("Watchtower"); font.pixelSize: 24 }
        Label {
            text: qsTr("Passwords found in data breaches, used in more than one place or easy to guess, and logins without two-factor authentication. To look for breaches, only the first 5 characters of each password's hash leave this computer.")
            wrapMode: Text.Wrap
            opacity: 0.8
            Layout.fillWidth: true
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.topMargin: 4
            Label {
                objectName: "watchtowerLastCheck"
                visible: root.w.breach_check === true
                text: backend.watchtowerChecking ? qsTr("Checking for breaches…")
                    : root.w.last_check ? qsTr("Last checked for breaches: %1").arg(new Date(root.w.last_check).toLocaleString(Qt.locale(), Locale.ShortFormat))
                    : qsTr("Not checked for breaches yet.")
                opacity: 0.7
                Layout.fillWidth: true
            }
            Label {
                objectName: "watchtowerOff"
                visible: root.w.breach_check === false
                text: qsTr("Breach check is off, so leaked passwords are not looked up. You can turn it on in Settings.")
                wrapMode: Text.Wrap
                color: "#d9a441"
                Layout.fillWidth: true
            }
            Button {
                objectName: "watchtowerCheck"
                visible: root.w.breach_check === true
                enabled: !backend.watchtowerChecking
                text: qsTr("Check now")
                onClicked: backend.checkWatchtower(false)
            }
        }
        Label {
            visible: root.w.breach_check === true && (root.w.unchecked || 0) > 0 && !backend.watchtowerChecking
            text: qsTr("%n password(s) not checked for breaches yet.", "", root.w.unchecked || 0)
            opacity: 0.7
        }
        Label {
            objectName: "watchtowerError"
            visible: !!root.w.error
            text: qsTr("Could not check for breaches: %1").arg(root.w.error || "")
            wrapMode: Text.Wrap
            color: "#e05555"
            Layout.fillWidth: true
        }
        Label {
            objectName: "watchtowerClean"
            visible: root.clean
            Layout.topMargin: 16
            text: qsTr("No problems found.")
            opacity: 0.7
        }

        SectionTitle {
            objectName: "watchtowerBreachedTitle"
            visible: root.breached.length > 0
            text: qsTr("Leaked (%1)").arg(root.breached.length)
            color: "#e05555"
        }
        Repeater {
            model: root.breached
            delegate: IssueRow {
                required property var modelData
                item: modelData
                onFix: root.fixItem(modelData.vault_id, modelData.id)
                section: "breached"
                detail: qsTr("Seen %Ln time(s) in data breaches. Change it on the site and here.", "", modelData.count)
            }
        }

        SectionTitle {
            objectName: "watchtowerReusedTitle"
            visible: root.reusedCount > 0
            text: qsTr("Reused (%1)").arg(root.reusedCount)
        }
        Repeater {
            model: root.reused
            delegate: ColumnLayout {
                id: group
                required property var modelData
                required property int index
                Layout.fillWidth: true
                spacing: 4
                Label {
                    text: qsTr("Same password in %n item(s)", "", group.modelData.total)
                    opacity: 0.6
                    font.pixelSize: 12
                    Layout.topMargin: group.index > 0 ? 6 : 0
                }
                Repeater {
                    model: group.modelData.items
                    delegate: IssueRow {
                        required property var modelData
                        item: modelData
                        onFix: root.fixItem(modelData.vault_id, modelData.id)
                        section: "reused"
                    }
                }
            }
        }

        SectionTitle {
            objectName: "watchtowerWeakTitle"
            visible: root.weak.length > 0
            text: qsTr("Weak (%1)").arg(root.weak.length)
        }
        Repeater {
            model: root.weak
            delegate: IssueRow {
                required property var modelData
                item: modelData
                onFix: root.fixItem(modelData.vault_id, modelData.id)
                section: "weak"
                detail: root.strengthText(modelData.strength)
            }
        }

        SectionTitle {
            objectName: "watchtowerNo2faTitle"
            visible: root.no2fa.length > 0
            text: qsTr("Without 2FA (%1)").arg(root.no2fa.length)
        }
        Label {
            visible: root.no2fa.length > 0
            text: qsTr("Turn on two-factor authentication on these sites and add the code to the item, or save a passkey for them.")
            wrapMode: Text.Wrap
            opacity: 0.6
            font.pixelSize: 12
            Layout.fillWidth: true
        }
        Repeater {
            model: root.no2fa
            delegate: IssueRow {
                required property var modelData
                item: modelData
                onFix: root.fixItem(modelData.vault_id, modelData.id)
                section: "no2fa"
            }
        }

        RowLayout {
            visible: root.ignored.length > 0
            Layout.topMargin: 16
            SectionTitle { text: qsTr("Ignored (%1)").arg(root.ignored.length); Layout.topMargin: 0; opacity: 0.7 }
            Button {
                objectName: "watchtowerShowIgnored"
                flat: true
                text: root.showIgnored ? qsTr("Hide") : qsTr("Show")
                onClicked: root.showIgnored = !root.showIgnored
            }
        }
        Repeater {
            model: root.showIgnored ? root.ignored : []
            delegate: IssueRow {
                required property var modelData
                item: modelData
                onFix: root.fixItem(modelData.vault_id, modelData.id)
                section: "ignored"
                isIgnored: true
                detail: qsTr("Comes back if the password changes.")
            }
        }
    }
}
