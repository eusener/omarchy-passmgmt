import QtQuick
import QtTest
import "../../src/ui/Formats.js" as F

// As regras do Formats.js contra os vetores compartilhados com o core
// (tests/fixtures/formats.json). Precisa de QML_XHR_ALLOW_FILE_READ=1.
TestCase {
    name: "Formats"

    property var vectors: null

    function initTestCase() {
        const xhr = new XMLHttpRequest()
        xhr.open("GET", Qt.resolvedUrl("../../../tests/fixtures/formats.json"), false)
        xhr.send()
        verify(xhr.responseText.length > 0, "vetores não encontrados")
        vectors = JSON.parse(xhr.responseText)
    }

    function check(name, fn) {
        const cases = vectors[name]
        verify(cases && cases.length > 0, name)
        for (let i = 0; i < cases.length; i++) {
            const c = cases[i]
            const want = c[c.length - 1]
            const got = fn.apply(null, c.slice(0, c.length - 1))
            compare(got, want, name + "(" + JSON.stringify(c.slice(0, c.length - 1)) + ")")
        }
    }

    function test_sharedVectors() {
        check("brand", F.brand)
        check("group", F.group)
        check("luhn", F.luhn)
        check("cvv_length", F.cvvLength)
        check("cpf_valid", F.cpfValid)
        check("mask_cpf", F.maskCpf)
        check("mask_cep", F.maskCep)
        check("mask_phone", F.maskPhone)
        check("mask_expiry", F.maskExpiry)
        check("mask_date", F.maskDate)
        check("expiry_display", F.expiryDisplay)
        check("expiry_canonical", F.expiryCanonical)
        check("date_display", F.dateDisplay)
        check("date_canonical", F.dateCanonical)
        check("expiry_expired", F.expiryExpired)
        check("date_expired", F.dateExpired)
    }

    function test_listsAndNames() {
        compare(F.STATES.length, 27)
        compare(F.brandName("visa"), "Visa")
        compare(F.brandName("Minha bandeira"), "Minha bandeira")
        compare(F.maxLength("amex"), 15)
        verify(/^\d{4}-\d{2}-\d{2}$/.test(F.today()))
    }
}
