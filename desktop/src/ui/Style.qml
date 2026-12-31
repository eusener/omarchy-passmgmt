pragma Singleton
import QtQuick
import QtCore
import "Tokens.js" as Tokens

// Tokens de design ao vivo: a paleta do tema atual (via `theme`, o Theme em
// C++) passada por Tokens.js, mais tipografia, espaçamentos, raios e o estado
// do vidro. Os componentes leem tudo daqui; nenhum outro QML tem cor fixa.
QtObject {
    id: style

    readonly property var _theme: typeof theme !== "undefined" ? theme : null
    readonly property var t: Tokens.compute(_theme ? _theme.palette : null,
                                            _theme ? _theme.dark : true,
                                            _theme ? _theme.wallpaperLuminance : -1)

    // Preferência local "Transparência" (configurações do app, não do cofre).
    readonly property Settings prefs: Settings {
        category: "appearance"
        property bool transparency: true
    }

    // Vidro só quando o compositor desfoca o que está atrás e o usuário quer.
    readonly property bool glass: !!_theme && _theme.hyprland && _theme.blur && prefs.transparency
    readonly property bool dark: t.dark

    // ---- cores
    readonly property color tint: t.tint
    readonly property real glassAlpha: t.glassAlpha
    readonly property color text: t.text
    readonly property color muted: t.muted
    readonly property color faint: t.faint
    readonly property color line: t.line
    readonly property color ink: t.ink
    readonly property color accent: t.accent
    readonly property color accentHi: t.accentHi
    readonly property color accentFg: t.accentFg
    readonly property color accA: t.accA
    readonly property color accB: t.accB
    readonly property color accLine: t.accLine
    readonly property color accGlow: t.accGlow
    readonly property color selection: t.selection
    readonly property color danger: t.danger
    readonly property color warn: t.warn
    readonly property color ok: t.ok
    readonly property color info: t.info
    readonly property color avatarFg: t.avatarFg
    readonly property color side: t.side
    readonly property color list: t.list
    readonly property color detail: t.detail
    readonly property color raised: t.raised

    readonly property color backdropLow: t.backdropLow
    readonly property color backdropHigh: t.backdropHigh

    // ---- camadas, da mais funda para a mais alta: o fundo (Backdrop), as
    // folhas das colunas, os cartões (com sombra) e os popups. As folhas deixam
    // o fundo aparecer; a da lateral é a mais fechada.
    readonly property color sideSheet: glass ? shade(0.26) : withAlpha(side, 0.72)
    readonly property color listSheet: glass ? shade(0.10) : withAlpha(list, 0.60)
    readonly property color cardShadow: shade(glass ? 0.22 : 0.34)

    // Véu claro (tema escuro) ou escuro (tema claro) com a opacidade dada.
    function veil(a) { return Qt.rgba(ink.r, ink.g, ink.b, a) }
    // Sombra: sempre preta.
    function shade(a) { return Qt.rgba(0, 0, 0, dark ? a : a * 0.35) }
    function withAlpha(c, a) { return Qt.rgba(c.r, c.g, c.b, a) }
    // Superfície de painéis e linhas das telas: véu claro no vidro, camada
    // elevada no opaco.
    readonly property color surface: glass ? veil(cardAlpha + 0.02) : raised
    // Fundo dos cartões: mais transparente quanto mais transparente o vidro.
    readonly property real cardAlpha: glass ? 0.03 + (1 - glassAlpha) * 0.06 : 0

    // "há 2 dias": o tempo desde `ms` (milissegundos), para rodapés e status.
    function relativeTime(ms) {
        if (!ms) return ""
        const minutes = Math.max(0, Math.round((Date.now() - ms) / 60000))
        if (minutes < 1) return qsTr("just now")
        if (minutes < 60) return qsTr("%n minute(s) ago", "", minutes)
        const hours = Math.round(minutes / 60)
        if (hours < 24) return qsTr("%n hour(s) ago", "", hours)
        const days = Math.round(hours / 24)
        if (days < 30) return qsTr("%n day(s) ago", "", days)
        return new Date(ms).toLocaleDateString(Qt.locale(), Locale.ShortFormat)
    }

    function avatarColor(id) { return t.avatars[Tokens.avatarIndex(id, t.avatars.length)] }
    function initial(title) { return Tokens.initial(title) }

    // ---- tipografia
    readonly property string sans: "Outfit"
    readonly property string mono: "JetBrains Mono"
    // Escala: 12, 14, 16, 20, 24 e 32. Um degrau por papel, para o tamanho
    // dizer o que importa: o título do item, depois os valores, depois o resto.
    readonly property QtObject size: QtObject {
        readonly property int caption: 12   // rótulos em caixa alta, atalhos
        readonly property int small: 12     // secundário
        readonly property int body: 14      // navegação, corpo e campos
        readonly property int row: 14       // títulos de linha de lista, busca
        readonly property int strong: 16    // valores do item
        readonly property int brand: 16
        readonly property int heading: 20   // título de seção e de diálogo
        readonly property int code: 24      // código 2FA
        readonly property int large: 24     // busca do acesso rápido, desbloqueio
        readonly property int title: 32     // título do item
        readonly property int page: 32      // título de página
        readonly property int stat: 32      // números da Watchtower
    }
    readonly property real captionSpacing: 0.96 // 0,08em em 12 px

    // ---- raios
    readonly property int windowRadius: _theme ? _theme.radius : 0
    readonly property QtObject radius: QtObject {
        readonly property int kbd: 4
        readonly property int logo: 8
        readonly property int control: 8   // navegação, botões
        readonly property int row: 12       // linhas, busca
        readonly property int card: 16
        readonly property int tile: 16
        readonly property int dialog: 24
    }

    // ---- espaçamentos: grade de 8 px, com meio passo (4) só dentro de um
    // componente. tests/grid_check.py confere todos os .qml.
    // ---- larguras
    readonly property int sidebarWidth: 240
    readonly property int listWidth: 344
}
