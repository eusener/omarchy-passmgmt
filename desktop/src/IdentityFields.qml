import QtQuick
import QtQuick.Layouts
import "ui"
import "ui/Formats.js" as F

// Identidade em três seções: Pessoal, Documentos e Endereço. CPF com máscara
// e dígito verificador, datas DD/MM/AAAA (guardadas AAAA-MM-DD), telefone e
// CEP com máscara, UF numa lista. Na leitura, seções e campos vazios somem.
// Nenhum dado vai para a rede (o CEP não é consultado).
ColumnLayout {
    id: root
    required property Item detail
    readonly property var d: detail.data_
    readonly property string today: F.today()

    spacing: 16
    Layout.fillWidth: true

    function dateWarning(v) { return v !== "" && !/^\d{4}-\d{2}-\d{2}$/.test(v) ? qsTr("Use DD/MM/YYYY") : "" }

    component DateField: FormField {
        detail: root.detail
        mono: true
        placeholder: qsTr("DD/MM/YYYY")
        mask: F.maskDate
        display: F.dateDisplay
        canonical: F.dateCanonical
        warning: root.dateWarning
        Layout.preferredWidth: 1
        Layout.fillWidth: true
    }
    component Text_: FormField {
        detail: root.detail
        Layout.preferredWidth: 1
        Layout.fillWidth: true
    }

    FormSection {
        objectName: "sectionPersonal"
        title: qsTr("Personal")
        FormLine { Text_ { key: "full_name"; label: qsTr("Full name") } }
        FormLine {
            FieldPair {
                DateField { key: "birth_date"; label: qsTr("Date of birth") }
                Text_ {
                    key: "phone"
                    label: qsTr("Phone")
                    mono: true
                    placeholder: "(00) 00000-0000"
                    mask: F.maskPhone
                }
            }
        }
        FormLine { Text_ { key: "email"; label: qsTr("Email") } }
    }

    FormSection {
        objectName: "sectionDocuments"
        title: qsTr("Documents")
        FormLine {
            Text_ {
                key: "cpf"
                label: "CPF"
                copy: "cpf"
                mono: true
                placeholder: "000.000.000-00"
                mask: F.maskCpf
                canonical: F.maskCpf
                warning: v => F.digits(v).length === 11 && !F.cpfValid(v) ? qsTr("Invalid CPF") : ""
            }
        }
        FormLine {
            FieldPair {
                Text_ { key: "rg"; label: "RG"; mono: true; Layout.preferredWidth: 1.4 }
                Text_ { key: "rg_issuer"; label: qsTr("Issuer"); placeholder: "SSP" }
                Text_ { key: "rg_state"; label: qsTr("State"); kind: "state" }
            }
        }
        FormLine {
            FieldPair {
                Text_ { key: "cnh_number"; label: qsTr("Driver's license (CNH)"); mono: true; Layout.preferredWidth: 1.2 }
                Text_ {
                    key: "cnh_category"
                    label: qsTr("Category")
                    kind: "choice"
                    choices: [["", "—"]].concat(F.CNH_CATEGORIES.map(c => [c, c]))
                }
                DateField {
                    key: "cnh_expiry"
                    label: qsTr("Expiry")
                    badge: F.dateExpired(root.d.cnh_expiry || "", root.today) ? qsTr("Expired") : ""
                }
            }
        }
        FormLine {
            FieldPair {
                Text_ { key: "passport_number"; label: qsTr("Passport"); mono: true }
                DateField {
                    key: "passport_expiry"
                    label: qsTr("Expiry")
                    badge: F.dateExpired(root.d.passport_expiry || "", root.today) ? qsTr("Expired") : ""
                }
            }
        }
        FormLine { Text_ { key: "other_document"; label: qsTr("Other document"); mono: true } }
        // Documento de uma versão anterior que o daemon ainda não migrou.
        FormLine { Text_ { key: "document_number"; label: qsTr("Document number"); mono: true; shown: value !== "" } }
    }

    FormSection {
        objectName: "sectionAddress"
        title: qsTr("Address")
        FormLine { Text_ { key: "address_line1"; label: qsTr("Street") } }
        FormLine {
            FieldPair {
                Text_ { key: "address_number"; label: qsTr("Number") }
                Text_ { key: "address_line2"; label: qsTr("Apartment, suite"); Layout.preferredWidth: 2 }
            }
        }
        FormLine {
            FieldPair {
                Text_ { key: "neighborhood"; label: qsTr("Neighborhood") }
                Text_ { key: "city"; label: qsTr("City") }
            }
        }
        FormLine {
            FieldPair {
                Text_ { key: "state"; label: qsTr("State"); kind: "state" }
                Text_ { key: "postal_code"; label: qsTr("Postal code"); mono: true; placeholder: "00000-000"; mask: F.maskCep; canonical: F.maskCep }
                Text_ { key: "country"; label: qsTr("Country") }
            }
        }
    }
}
