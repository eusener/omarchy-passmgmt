import QtQuick
import QtQuick.Layouts
import QtTest
import "../../src/ui"
import "../../src/ui/Formats.js" as F

// Campos dos formulários de cartão e identidade: máscara ao digitar, valor
// canônico, aviso que não bloqueia, linha que vira coluna e as UFs.
Item {
    id: scene
    width: 600
    height: 700

    property string cpf: ""
    property string expiry: "08/2030"
    property string uf: ""

    Column {
        width: parent.width
        spacing: 8
        MaskedField {
            id: cpfField
            width: 300
            value: scene.cpf
            mask: F.maskCpf
            canonical: F.maskCpf
            warning: v => v !== "" && F.digits(v).length === 11 && !F.cpfValid(v) ? "CPF inválido" : ""
            onEdited: v => scene.cpf = v
        }
        MaskedField {
            id: expiryField
            width: 200
            value: scene.expiry
            mask: F.maskExpiry
            display: F.expiryDisplay
            canonical: F.expiryCanonical
            onEdited: v => scene.expiry = v
        }
        FieldPair {
            id: pair
            width: 600
            MaskedField { Layout.preferredWidth: 1 }
            MaskedField { Layout.preferredWidth: 1 }
            MaskedField { Layout.preferredWidth: 1 }
        }
        Row {
            spacing: 8
            CardPreview { id: current; width: 280; itemId: "c1"; holder: "Ana Souza"; last4: "1111"; brand: "visa"; expiry: "08/2099"; kind: "credit" }
            CardPreview { id: old; width: 280; itemId: "c2"; holder: "Ana"; last4: "4444"; brand: "mastercard"; expiry: "01/2020"; issuer: "Nubank" }
        }
        StatePicker {
            id: picker
            value: scene.uf
            onPicked: v => scene.uf = v
        }
    }

    TestCase {
        name: "FormFields"
        when: windowShown

        function test_maskAndCanonicalValue() {
            cpfField.field.forceActiveFocus()
            keyClick("5"); keyClick("2"); keyClick("9"); keyClick("9")
            compare(cpfField.field.text, "529.9")
            for (const k of "8224725") keyClick(k)
            compare(cpfField.field.text, "529.982.247-25")
            compare(scene.cpf, "529.982.247-25")
            compare(cpfField.warningText, "")
        }

        function test_warningDoesNotBlock() {
            scene.cpf = ""
            cpfField.field.forceActiveFocus()
            cpfField.field.selectAll()
            for (const k of "52998224724") keyClick(k)
            compare(cpfField.warningText, "CPF inválido")
            verify(cpfField.field.invalid)
            // O valor continua sendo emitido (salvar não é bloqueado).
            compare(scene.cpf, "529.982.247-24")
        }

        function test_displayAndCanonicalDiffer() {
            compare(expiryField.field.text, "08/30")
            expiryField.field.forceActiveFocus()
            expiryField.field.selectAll()
            for (const k of "1231") keyClick(k)
            compare(expiryField.field.text, "12/31")
            compare(scene.expiry, "12/2031")
            // Trocado por fora: o campo acompanha.
            scene.expiry = "01/2029"
            compare(expiryField.field.text, "01/29")
        }

        function test_pairStacksWhenNarrow() {
            verify(!pair.stacked)
            compare(pair.columns, 3)
            pair.width = 300
            verify(pair.stacked)
            compare(pair.columns, 1)
            pair.width = 600
        }

        function child(root, name) {
            for (let i = 0; i < root.children.length; i++) {
                const c = root.children[i]
                if (c.objectName === name) return c
                const found = child(c, name)
                if (found) return found
            }
            return null
        }

        function test_cardPreview() {
            compare(current.height, Math.round(280 * 54 / 85.6))
            compare(child(current, "previewBrand").text, "Visa")
            verify(child(current, "previewNumber").text.endsWith("1111"))
            compare(child(current, "previewExpiry").text, "08/99")
            compare(child(current, "previewHolder").text, "ANA SOUZA")
            verify(!child(current, "previewExpired").visible)
            compare(child(current, "previewIssuer").text, "Credit")
            verify(old.expired)
            verify(child(old, "previewExpired").visible)
            compare(child(old, "previewIssuer").text, "Nubank")
            // Nunca o número inteiro.
            verify(child(old, "previewNumber").text.indexOf("•") === 0)
        }

        function test_statePicker() {
            compare(picker.count, 28)
            compare(picker.displayText, "—")
            scene.uf = "SP"
            compare(picker.displayText, "SP")
            // Valor importado fora da lista: aparece, não se perde.
            scene.uf = "Lisboa"
            compare(picker.displayText, "Lisboa")
            scene.uf = ""
        }
    }
}
