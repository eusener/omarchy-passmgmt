.pragma library
// Regras de formato de cartão e identidade, para a máscara e os avisos
// enquanto o usuário digita. São as mesmas de crates/core/src/vault/formats.rs;
// as duas implementações passam pelos vetores de tests/fixtures/formats.json.
//
// Guardado: validade MM/AAAA, datas AAAA-MM-DD, CPF 000.000.000-00,
// CEP 00000-000, número do cartão só com dígitos. Fora do formato, o valor
// fica como está (a validação só avisa).

function digits(s) { return String(s || "").replace(/\D/g, "") }

// Faixas de BIN da Elo (seis primeiros dígitos, inclusivas).
var ELO = [
    [401178, 401179], [431274, 431274], [438935, 438935], [451416, 451416], [457393, 457393],
    [457631, 457632], [504175, 504175], [506699, 506778], [509000, 509999], [627780, 627780],
    [636297, 636297], [636368, 636368], [650031, 650033], [650035, 650051], [650405, 650439],
    [650485, 650538], [650541, 650598], [650700, 650718], [650720, 650727], [650901, 650978],
    [651652, 651679], [655000, 655019], [655021, 655058]
]
var HIPERCARD = ["606282", "384100", "384140", "384160"]

// Nomes para mostrar.
var BRANDS = [
    { id: "visa", name: "Visa" },
    { id: "mastercard", name: "Mastercard" },
    { id: "elo", name: "Elo" },
    { id: "amex", name: "Amex" },
    { id: "hipercard", name: "Hipercard" }
]

function brandName(id) {
    const key = String(id || "").trim().toLowerCase()
    for (let i = 0; i < BRANDS.length; i++)
        if (BRANDS[i].id === key) return BRANDS[i].name
    return String(id || "").trim()
}

function brand(number) {
    const d = digits(number)
    if (d === "") return ""
    if (d.length >= 6) {
        const bin = parseInt(d.slice(0, 6), 10)
        for (let i = 0; i < ELO.length; i++)
            if (bin >= ELO[i][0] && bin <= ELO[i][1]) return "elo"
        for (let i = 0; i < HIPERCARD.length; i++)
            if (d.indexOf(HIPERCARD[i]) === 0) return "hipercard"
    }
    const two = d.length >= 2 ? parseInt(d.slice(0, 2), 10) : -1
    const four = d.length >= 4 ? parseInt(d.slice(0, 4), 10) : -1
    if (two === 34 || two === 37) return "amex"
    if ((two >= 51 && two <= 55) || (four >= 2221 && four <= 2720)) return "mastercard"
    if (d[0] === "4") return "visa"
    return ""
}

function groups(brandId) { return brandId === "amex" ? [4, 6, 5] : [4, 4, 4, 4, 3] }

function group(number) {
    let rest = digits(number)
    const out = []
    const sizes = groups(brand(rest))
    for (let i = 0; i < sizes.length && rest.length > 0; i++) {
        out.push(rest.slice(0, sizes[i]))
        rest = rest.slice(sizes[i])
    }
    if (rest.length > 0) out.push(rest)
    return out.join(" ")
}

// Tamanho máximo do número para a bandeira.
function maxLength(brandId) { return brandId === "amex" ? 15 : 19 }

function luhn(number) {
    const d = digits(number)
    if (d.length < 12 || d.length > 19) return false
    let sum = 0
    for (let i = 0; i < d.length; i++) {
        let x = d.charCodeAt(d.length - 1 - i) - 48
        if (i % 2 === 1) { x *= 2; if (x > 9) x -= 9 }
        sum += x
    }
    return sum % 10 === 0
}

function cvvLength(brandId) { return brandId === "amex" ? 4 : 3 }

function cpfValid(cpf) {
    const d = digits(cpf)
    if (d.length !== 11 || /^(\d)\1{10}$/.test(d)) return false
    const check = function (len) {
        let sum = 0
        for (let i = 0; i < len; i++) sum += (d.charCodeAt(i) - 48) * (len + 1 - i)
        const r = sum * 10 % 11
        return r === 10 ? 0 : r
    }
    return check(9) === d.charCodeAt(9) - 48 && check(10) === d.charCodeAt(10) - 48
}

// Grupos e separadores aplicados aos dígitos, sem separador no fim.
function mask(d, parts) {
    let out = ""
    let rest = d
    for (let i = 0; i < parts.length && rest.length > 0; i++) {
        out += rest.slice(0, parts[i][0])
        rest = rest.slice(parts[i][0])
        if (rest.length > 0) out += parts[i][1]
    }
    return out + rest
}

function maskCpf(s) { return mask(digits(s).slice(0, 11), [[3, "."], [3, "."], [3, "-"], [2, ""]]) }
function maskCep(s) { return mask(digits(s).slice(0, 8), [[5, "-"], [3, ""]]) }
function maskExpiry(s) { return mask(digits(s).slice(0, 4), [[2, "/"], [2, ""]]) }
function maskDate(s) { return mask(digits(s).slice(0, 8), [[2, "/"], [2, "/"], [4, ""]]) }

function maskPhone(s) {
    s = String(s || "")
    if (/^\s*\+/.test(s)) return s
    const d = digits(s).slice(0, 11)
    if (d === "") return ""
    if (d.length <= 2) return "(" + d
    const ddd = d.slice(0, 2)
    const rest = d.slice(2)
    let local = rest
    if (rest.length === 9) local = rest.slice(0, 5) + "-" + rest.slice(5)
    else if (rest.length > 4) local = rest.slice(0, 4) + "-" + rest.slice(4)
    return "(" + ddd + ") " + local
}

function parseMonthYear(expiry) {
    const m = /^(\d{2})\/(\d{4})$/.exec(String(expiry || ""))
    if (!m) return null
    const month = parseInt(m[1], 10)
    return month >= 1 && month <= 12 ? { month: month, year: parseInt(m[2], 10) } : null
}

function pad(n, w) { let s = String(n); while (s.length < w) s = "0" + s; return s }

function expiryDisplay(expiry) {
    const p = parseMonthYear(expiry)
    return p ? pad(p.month, 2) + "/" + pad(p.year % 100, 2) : String(expiry || "")
}

function expiryCanonical(input) {
    input = String(input || "")
    const d = digits(input)
    let m, y
    if (d.length === 4) { m = d.slice(0, 2); y = "20" + d.slice(2) }
    else if (d.length === 6) { m = d.slice(0, 2); y = d.slice(2) }
    else return input
    const month = parseInt(m, 10)
    return month >= 1 && month <= 12 ? m + "/" + y : input
}

function validDay(y, m, d) {
    const leap = (y % 4 === 0 && y % 100 !== 0) || y % 400 === 0
    const max = [31, leap ? 29 : 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][m - 1]
    return max !== undefined && d >= 1 && d <= max
}

function parseIso(date) {
    const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(String(date || ""))
    if (!m) return null
    const y = parseInt(m[1], 10), mo = parseInt(m[2], 10), d = parseInt(m[3], 10)
    return validDay(y, mo, d) ? { year: y, month: mo, day: d } : null
}

function dateDisplay(date) {
    const p = parseIso(date)
    return p ? pad(p.day, 2) + "/" + pad(p.month, 2) + "/" + pad(p.year, 4) : String(date || "")
}

function dateCanonical(input) {
    input = String(input || "")
    if (parseIso(input)) return input
    const d = digits(input)
    if (d.length !== 8) return input
    const day = parseInt(d.slice(0, 2), 10), month = parseInt(d.slice(2, 4), 10), year = parseInt(d.slice(4), 10)
    return validDay(year, month, day) ? d.slice(4) + "-" + d.slice(2, 4) + "-" + d.slice(0, 2) : input
}

function expiryExpired(expiry, today) {
    const e = parseMonthYear(expiry), t = parseIso(today)
    if (!e || !t) return false
    return e.year < t.year || (e.year === t.year && e.month < t.month)
}

function dateExpired(date, today) {
    const d = parseIso(date), t = parseIso(today)
    if (!d || !t) return false
    return d.year * 10000 + d.month * 100 + d.day < t.year * 10000 + t.month * 100 + t.day
}

// Hoje, AAAA-MM-DD, no fuso local.
function today() {
    const n = new Date()
    return pad(n.getFullYear(), 4) + "-" + pad(n.getMonth() + 1, 2) + "-" + pad(n.getDate(), 2)
}

// Unidades da federação, para os seletores de UF.
var STATES = ["AC", "AL", "AP", "AM", "BA", "CE", "DF", "ES", "GO", "MA", "MT", "MS", "MG", "PA", "PB",
              "PR", "PE", "PI", "RJ", "RN", "RS", "RO", "RR", "SC", "SP", "SE", "TO"]

// Categorias vigentes da CNH.
var CNH_CATEGORIES = ["A", "B", "AB", "C", "D", "E", "AC", "AD", "AE", "ACC"]
