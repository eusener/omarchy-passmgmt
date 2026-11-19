import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "ui"

// Watchtower: senhas vazadas, reutilizadas e fracas, e logins sem 2FA, com
// atalho para corrigir cada item. A análise é local; só a checagem de
// vazamentos consulta a rede, com o prefixo de 5 caracteres do hash.
Flickable {
    id: root
    SmoothWheel { flickable: root }
    objectName: "watchtowerPage"
    contentHeight: column.implicitHeight + 56
    clip: true
    boundsBehavior: Flickable.StopAtBounds
    ScrollBar.vertical: GScrollBar {}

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
    function scrollTo(item) { if (item.visible) root.contentY = Math.min(item.mapToItem(column, 0, 0).y + 24, Math.max(0, root.contentHeight - root.height)) }

    ColumnLayout {
        id: column
        x: 36
        y: 28
        width: Math.min(root.width - 72, 908)
        spacing: 20

        RowLayout {
            spacing: 16
            Layout.fillWidth: true
            ColumnLayout {
                spacing: 6
                Layout.fillWidth: true
                Text {
                    text: qsTr("Watchtower")
                    font.pixelSize: Style.size.page
                    font.weight: Font.DemiBold
                    color: Style.text
                }
                Text {
                    objectName: "watchtowerLastCheck"
                    visible: root.w.breach_check === true
                    readonly property int total: backend.vaults.reduce((n, v) => n + (v.items || 0), 0)
                    text: (backend.watchtowerChecking ? qsTr("Checking for breaches…")
                        : root.w.last_check ? qsTr("Checked %1 across %n item(s).", "", total).arg(Style.relativeTime(root.w.last_check))
                        : qsTr("Not checked for breaches yet."))
                        + " " + qsTr("Passwords are checked without leaving your device.")
                    font.pixelSize: Style.size.body
                    color: Style.muted
                    wrapMode: Text.Wrap
                    Layout.fillWidth: true
                }
                Text {
                    visible: root.w.breach_check !== true
                    text: qsTr("Passwords found in data breaches, used in more than one place or easy to guess, and logins without two-factor authentication.")
                    font.pixelSize: Style.size.body
                    color: Style.muted
                    wrapMode: Text.Wrap
                    Layout.fillWidth: true
                }
            }
            GButton {
                objectName: "watchtowerCheck"
                visible: root.w.breach_check === true
                enabled: !backend.watchtowerChecking
                iconName: "refresh-cw"
                text: qsTr("Check now")
                Layout.alignment: Qt.AlignTop
                onClicked: backend.checkWatchtower(false)
            }
        }

        // Os quatro números; clicar leva à seção.
        GridLayout {
            columns: root.width > 720 ? 4 : 2
            columnSpacing: 12
            rowSpacing: 12
            Layout.fillWidth: true
            StatTile { label: qsTr("Leaked"); count: root.breached.length; tone: Style.danger; alert: count > 0; onClicked: root.scrollTo(breachedCard) }
            StatTile { label: qsTr("Reused"); count: root.reusedCount; tone: Style.warn; onClicked: root.scrollTo(reusedCard) }
            StatTile { label: qsTr("Weak passwords"); count: root.weak.length; tone: Style.warn; onClicked: root.scrollTo(weakCard) }
            StatTile { label: qsTr("Without 2FA"); count: root.no2fa.length; tone: Style.info; onClicked: root.scrollTo(no2faCard) }
        }

        Banner {
            objectName: "watchtowerOff"
            visible: root.w.breach_check === false
            kind: "warn"
            text: qsTr("Breach check is off, so leaked passwords are not looked up. You can turn it on in Settings.")
        }
        Banner {
            visible: root.w.breach_check === true && (root.w.unchecked || 0) > 0 && !backend.watchtowerChecking
            kind: "info"
            text: qsTr("%n password(s) not checked for breaches yet.", "", root.w.unchecked || 0)
        }
        Banner {
            objectName: "watchtowerError"
            visible: !!root.w.error
            kind: "danger"
            text: qsTr("Could not check for breaches: %1").arg(root.w.error || "")
        }
        Banner {
            objectName: "watchtowerClean"
            visible: root.clean
            kind: "ok"
            text: qsTr("No problems found.")
        }

        IssueCard {
            id: breachedCard
            visible: root.breached.length > 0
            iconName: "triangle-alert"
            tone: Style.danger
            titleName: "watchtowerBreachedTitle"
            title: qsTr("Leaked (%1)").arg(root.breached.length)
            description: qsTr("Seen in known data breaches. Change these first.")
            Repeater {
                model: root.breached
                delegate: IssueRow {
                    required property var modelData
                    required property int index
                    item: modelData
                    first: index === 0
                    section: "breached"
                    primary: true
                    fixText: qsTr("Change password")
                    detail: qsTr("Seen %Ln time(s) in data breaches. Change it on the site and here.", "", modelData.count)
                    onFix: root.fixItem(modelData.vault_id, modelData.id)
                }
            }
        }

        IssueCard {
            id: reusedCard
            visible: root.reusedCount > 0
            iconName: "copy"
            tone: Style.warn
            titleName: "watchtowerReusedTitle"
            title: qsTr("Reused (%1)").arg(root.reusedCount)
            description: qsTr("The same password on more than one site.")
            Repeater {
                model: root.reused
                delegate: ColumnLayout {
                    id: group
                    required property var modelData
                    required property int index
                    spacing: 0
                    Layout.fillWidth: true
                    Text {
                        visible: root.reused.length > 1
                        text: qsTr("Same password in %n item(s)", "", group.modelData.total)
                        font.pixelSize: Style.size.caption
                        font.weight: Font.Medium
                        font.letterSpacing: Style.captionSpacing
                        font.capitalization: Font.AllUppercase
                        color: Style.faint
                        leftPadding: 16
                        topPadding: 10
                        bottomPadding: 4
                    }
                    Repeater {
                        model: group.modelData.items
                        delegate: IssueRow {
                            required property var modelData
                            required property int index
                            item: modelData
                            first: index === 0 && root.reused.length === 1
                            section: "reused"
                            onFix: root.fixItem(modelData.vault_id, modelData.id)
                        }
                    }
                }
            }
        }

        IssueCard {
            id: weakCard
            visible: root.weak.length > 0
            iconName: "shield-alert"
            tone: Style.warn
            titleName: "watchtowerWeakTitle"
            title: qsTr("Weak (%1)").arg(root.weak.length)
            description: qsTr("Short or easy to guess.")
            Repeater {
                model: root.weak
                delegate: IssueRow {
                    required property var modelData
                    required property int index
                    item: modelData
                    first: index === 0
                    section: "weak"
                    detail: root.strengthText(modelData.strength)
                    onFix: root.fixItem(modelData.vault_id, modelData.id)
                }
            }
        }

        IssueCard {
            id: no2faCard
            visible: root.no2fa.length > 0
            iconName: "shield"
            tone: Style.info
            titleName: "watchtowerNo2faTitle"
            title: qsTr("Without 2FA (%1)").arg(root.no2fa.length)
            description: qsTr("Turn on two-factor authentication on these sites and add the code to the item, or save a passkey for them.")
            Repeater {
                model: root.no2fa
                delegate: IssueRow {
                    required property var modelData
                    required property int index
                    item: modelData
                    first: index === 0
                    section: "no2fa"
                    onFix: root.fixItem(modelData.vault_id, modelData.id)
                }
            }
        }

        IssueCard {
            visible: root.ignored.length > 0
            iconName: "eye-off"
            tone: Style.faint
            title: qsTr("Ignored (%1)").arg(root.ignored.length)
            description: qsTr("Comes back if the password changes.")
            headerAction: GButton {
                objectName: "watchtowerShowIgnored"
                variant: "ghost"
                text: root.showIgnored ? qsTr("Hide") : qsTr("Show")
                onClicked: root.showIgnored = !root.showIgnored
            }
            Repeater {
                model: root.showIgnored ? root.ignored : []
                delegate: IssueRow {
                    required property var modelData
                    required property int index
                    item: modelData
                    first: index === 0
                    section: "ignored"
                    isIgnored: true
                    onFix: root.fixItem(modelData.vault_id, modelData.id)
                }
            }
        }
    }

    // Bloco de resumo: um ponto da cor do problema, o nome e o número.
    component StatTile: AbstractButton {
        id: tile
        property string label
        property int count
        property color tone
        property bool alert: false
        // Mesma largura preferida: a grade divide o espaço por igual.
        Layout.fillWidth: true
        Layout.preferredWidth: 100
        implicitHeight: 96
        hoverEnabled: true
        Accessible.name: label + ": " + count
        contentItem: ColumnLayout {
            spacing: 10
            RowLayout {
                spacing: 8
                StatusDot { color: tile.tone }
                Text { text: tile.label; font.pixelSize: Style.size.small; color: Style.muted }
            }
            Text {
                text: tile.count
                font.pixelSize: Style.size.stat
                font.weight: Font.DemiBold
                color: Style.text
            }
            Item { Layout.fillHeight: true }
        }
        padding: 16
        background: Rectangle {
            radius: Style.radius.tile
            color: tile.alert ? Style.withAlpha(Style.danger, 0.10) : Style.glass ? Style.veil(tile.hovered ? 0.08 : 0.05) : Style.raised
            border.width: tile.visualFocus ? 2 : 1
            border.color: tile.visualFocus ? Style.accent : tile.alert ? Style.withAlpha(Style.danger, 0.40) : Style.line
            Rectangle {
                visible: Style.glass
                x: Style.radius.tile * 0.6
                y: 1
                width: parent.width - 2 * x
                height: 1
                color: Qt.rgba(1, 1, 1, 0.10)
            }
        }
    }

    // Seção em cartão: ícone, título, descrição e as linhas.
    component IssueCard: Card {
        id: card
        property string iconName
        property color tone
        property string title
        property string titleName
        property string description
        property alias headerAction: actionSlot.data
        cardRadius: Style.radius.tile
        Layout.fillWidth: true
        RowLayout {
            spacing: 10
            Layout.fillWidth: true
            Layout.margins: 14
            Layout.leftMargin: 16
            Layout.rightMargin: 16
            Icon { name: card.iconName; size: 18; color: card.tone }
            Text {
                objectName: card.titleName
                text: card.title
                font.pixelSize: Style.size.strong
                font.weight: Font.DemiBold
                color: Style.text
            }
            Text {
                text: card.description
                font.pixelSize: Style.size.small
                color: Style.muted
                horizontalAlignment: Text.AlignRight
                elide: Text.ElideRight
                Layout.fillWidth: true
            }
            RowLayout { id: actionSlot; visible: children.length > 0 }
        }
    }

    // Uma linha de item: avatar, título, usuário e cofre, o detalhe e as ações.
    component IssueRow: ColumnLayout {
        id: row
        required property var item
        property string detail: ""
        property string section: ""
        property bool isIgnored: false
        property bool first: false
        property bool primary: false
        property string fixText: qsTr("Fix")
        // Componentes inline não enxergam os ids do arquivo: quem usa a linha
        // trata o "Corrigir".
        signal fix()
        spacing: 0
        Layout.fillWidth: true
        Hairline { Layout.fillWidth: true }
        RowLayout {
            spacing: 12
            Layout.fillWidth: true
            Layout.margins: 12
            Layout.leftMargin: 16
            Layout.rightMargin: 16
            Avatar { itemId: row.item.id || ""; title: row.item.title || ""; size: 32 }
            ColumnLayout {
                spacing: 2
                Layout.fillWidth: true
                Text { text: row.item.title || ""; font.pixelSize: Style.size.body; font.weight: Font.Medium; color: Style.text; elide: Text.ElideRight; Layout.fillWidth: true }
                Text {
                    text: [row.item.username, row.item.vault].filter(x => !!x).join(" · ")
                    visible: text !== ""
                    font.pixelSize: Style.size.small
                    color: Style.muted
                    elide: Text.ElideRight
                    Layout.fillWidth: true
                }
                Text {
                    visible: row.detail !== ""
                    text: row.detail
                    font.pixelSize: Style.size.small
                    color: row.isIgnored ? Style.faint : Style.warn
                    wrapMode: Text.Wrap
                    Layout.fillWidth: true
                }
            }
            GButton {
                objectName: (row.isIgnored ? "watchtowerUnignore_" : "watchtowerIgnore_") + row.section + "_" + row.item.id
                variant: "ghost"
                small: true
                text: row.isIgnored ? qsTr("Show again") : qsTr("Ignore")
                onClicked: backend.ignoreInWatchtower(row.item.vault_id, row.item.id, !row.isIgnored)
                HoverHandler { id: ignoreHover }
                GToolTip { visible: ignoreHover.hovered && !row.isIgnored; text: qsTr("Hide this item's alerts until its password changes.") }
            }
            GButton {
                objectName: "watchtowerFix_" + row.section + "_" + row.item.id
                visible: !row.isIgnored
                variant: row.primary ? "primary" : "secondary"
                small: true
                text: row.fixText
                onClicked: row.fix()
            }
        }
    }
}
