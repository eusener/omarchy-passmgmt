import QtQuick
import QtQuick.Layouts
import "ui"
import "ui/Formats.js" as F

// Cartão: a prévia desenhada e os campos próprios. O número sai agrupado
// conforme a bandeira, que é detectada pelo número sem sobrescrever a escolhida
// à mão; validade e "válido desde" com máscara MM/AA; código de segurança com
// 3 ou 4 dígitos. Os avisos nunca impedem salvar.
ColumnLayout {
    id: root
    required property Item detail
    readonly property var d: detail.data_
    readonly property bool editing: detail.editing
    // Bandeira em vigor: a escolhida, ou a detectada pelo número.
    readonly property string digits: F.digits(d.number || "")
    readonly property string brandId: (d.brand || "") !== "" ? String(d.brand).toLowerCase()
        : editing ? F.brand(digits) : (backend.selected.card || {}).brand || ""
    readonly property bool expired: F.expiryExpired(d.expiry || "", F.today())

    spacing: 18
    Layout.fillWidth: true

    CardPreview {
        objectName: "cardPreview"
        itemId: detail.shown.id || detail.shown.title || ""
        holder: root.d.holder || ""
        brand: root.brandId
        // Lendo, o número vem mascarado: os últimos dígitos chegam à parte.
        last4: root.editing || backend.revealed ? root.digits.slice(-4) : (backend.selected.card || {}).last4 || ""
        expiry: root.d.expiry || ""
        kind: root.d.kind || ""
        issuer: root.d.issuer || ""
    }

    FormSection {
        FormLine {
            FormField { detail: root.detail; key: "holder"; label: qsTr("Cardholder") }
        }
        FormLine {
            FormField {
                detail: root.detail
                key: "number"
                label: qsTr("Number")
                copy: "number"
                secret: true
                mono: true
                mask: v => F.group(F.digits(v).slice(0, F.maxLength(F.brand(v))))
                display: F.group
                canonical: F.digits
                warning: v => F.digits(v).length >= 13 && !F.luhn(v) ? qsTr("Invalid card number") : ""
                // A bandeira acompanha o número enquanto ninguém a escolheu à mão.
                write: v => {
                    const data = Object.assign({}, root.d)
                    const before = F.brand(data.number || "")
                    data.number = v
                    if ((data.brand || "") === "" || data.brand === before)
                        data.brand = F.brand(v)
                    root.detail.change(["data"], data)
                }
            }
        }
        FormLine {
            FieldPair {
                FormField {
                    detail: root.detail
                    key: "expiry"
                    label: qsTr("Expiry")
                    placeholder: qsTr("MM/YY")
                    mono: true
                    mask: F.maskExpiry
                    display: F.expiryDisplay
                    canonical: F.expiryCanonical
                    warning: v => v !== "" && !/^\d{2}\/\d{4}$/.test(v) ? qsTr("Use MM/YY") : ""
                    badge: root.expired ? qsTr("Expired") : ""
                    Layout.preferredWidth: 1
                    Layout.fillWidth: true
                }
                FormField {
                    detail: root.detail
                    key: "cvv"
                    label: qsTr("Security code")
                    copy: "cvv"
                    secret: true
                    mono: true
                    mask: v => F.digits(v).slice(0, F.cvvLength(root.brandId))
                    warning: v => v !== "" && F.digits(v).length !== F.cvvLength(root.brandId)
                        ? qsTr("%n digit(s)", "", F.cvvLength(root.brandId)) : ""
                    Layout.preferredWidth: 1
                    Layout.fillWidth: true
                }
            }
        }
        FormLine {
            FieldPair {
                FormField {
                    detail: root.detail
                    key: "valid_from"
                    label: qsTr("Valid from")
                    placeholder: qsTr("MM/YY")
                    mono: true
                    mask: F.maskExpiry
                    display: F.expiryDisplay
                    canonical: F.expiryCanonical
                    warning: v => v !== "" && !/^\d{2}\/\d{4}$/.test(v) ? qsTr("Use MM/YY") : ""
                    Layout.preferredWidth: 1
                    Layout.fillWidth: true
                }
                FormField {
                    detail: root.detail
                    key: "pin"
                    label: qsTr("PIN")
                    secret: true
                    mono: true
                    mask: v => F.digits(v).slice(0, 12)
                    Layout.preferredWidth: 1
                    Layout.fillWidth: true
                }
            }
        }
        FormLine {
            FormField {
                detail: root.detail
                key: "kind"
                label: qsTr("Type")
                kind: "segmented"
                choices: [["credit", qsTr("Credit")], ["debit", qsTr("Debit")], ["multiple", qsTr("Credit and debit")]]
            }
        }
        FormLine {
            FieldPair {
                FormField {
                    detail: root.detail
                    key: "brand"
                    label: qsTr("Brand")
                    kind: "choice"
                    choices: [["", "—"]].concat(F.BRANDS.map(b => [b.id, b.name]))
                    Layout.preferredWidth: 1
                    Layout.fillWidth: true
                }
                FormField {
                    detail: root.detail
                    key: "issuer"
                    label: qsTr("Bank")
                    Layout.preferredWidth: 1
                    Layout.fillWidth: true
                }
            }
        }
    }
}
