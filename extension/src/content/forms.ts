// Field and form detection. Plain functions over the DOM, so the vitest
// fixtures exercise them without a browser.
//
// The `autocomplete` attribute wins when a site sets it; otherwise the field's
// type, name, id, placeholder, aria-label and label text decide, in English
// and Portuguese.

export type FieldRole =
  | "username"
  | "current-password"
  | "new-password"
  | "confirm-password"
  | "otp"
  | "cc-name"
  | "cc-number"
  | "cc-exp"
  | "cc-exp-month"
  | "cc-exp-year"
  | "cc-csc"
  | "name"
  | "email"
  | "tel"
  | "address-line1"
  | "address-line2"
  | "city"
  | "state"
  | "postal-code"
  | "country"
  | "bday"
  | "cpf"
  | "address-number"
  | "neighborhood"
  | "document";

export type FormKind = "login" | "signup" | "change-password" | "card" | "identity" | "2fa";

export type Field = HTMLInputElement | HTMLSelectElement;

export interface DetectedForm {
  kind: FormKind;
  root: Element;
  fields: Partial<Record<FieldRole, Field>>;
  /** Every password field in form order (new + confirmation get the same value). */
  passwords: HTMLInputElement[];
}

const IGNORED_TYPES = new Set(["hidden", "submit", "button", "reset", "checkbox", "radio", "file", "image", "range", "color"]);

const AUTOCOMPLETE: Record<string, FieldRole> = {
  username: "username",
  "current-password": "current-password",
  "new-password": "new-password",
  "one-time-code": "otp",
  "cc-name": "cc-name",
  "cc-number": "cc-number",
  "cc-exp": "cc-exp",
  "cc-exp-month": "cc-exp-month",
  "cc-exp-year": "cc-exp-year",
  "cc-csc": "cc-csc",
  name: "name",
  email: "email",
  tel: "tel",
  "street-address": "address-line1",
  "address-line1": "address-line1",
  "address-line2": "address-line2",
  "address-level2": "city",
  "address-level1": "state",
  "postal-code": "postal-code",
  country: "country",
  "country-name": "country",
  bday: "bday",
};

const HINTS: Array<[FieldRole, RegExp]> = [
  // Antes do cartão: "dd/mm/aaaa" de um nascimento não é a validade "mm/aa".
  ["bday", /birth|nascimento|\bbday\b/],
  ["cc-csc", /\b(cvc|cvv|csc|cid)\b|security.?code|c[oó]digo.?de.?seguran/],
  ["cc-name", /card.?holder|name.?on.?card|holder|titular|nome.*cart|impresso/],
  ["cc-number", /card.?(num|no\b)|cc.?num|n[uú]mero.?do.?cart|cart[aã]o|\bpan\b/],
  ["cc-exp-month", /exp.*(month|\bmm\b)|(month|m[eê]s).*(exp|valid|venc)|cc.?month/],
  ["cc-exp-year", /exp.*(year|\byy)|(year|ano).*(exp|valid|venc)|cc.?year/],
  ["cc-exp", /expir|expiry|exp.?date|validade|vencimento|\bmm\s*\/\s*(aa|yy)/],
  ["otp", /\botp\b|totp|2fa|\bmfa\b|one.?time|verification|verifica[cç][aã]o|authenticat|autentica|c[oó]digo|\bcode\b|token/],
  ["cpf", /\bcpf\b/],
  ["document", /\brg\b|document|passaporte|passport/],
  ["postal-code", /zip|postal|\bcep\b/],
  ["neighborhood", /bairro|district|neighbou?rhood/],
  ["city", /\bcity\b|cidade|munic[ií]pio/],
  ["state", /\bstate\b|estado|\buf\b|province|prov[ií]ncia/],
  ["country", /country|pa[ií]s/],
  ["address-line2", /address.?(line)?.?2|complemento|apartment|apto/],
  // "Número" sozinho só é o do endereço num formulário com endereço (ver analyze).
  ["address-number", /address.?number|street.?number|house.?number|\bn[uú]mero\b|\bnum\b|^n[º°o]\.?$/],
  ["address-line1", /address|endere[cç]o|logradouro|\brua\b|street/],
  ["tel", /phone|\btel\b|telefone|celular|mobile/],
  ["email", /e-?mail/],
  ["username", /user|login|usu[aá]rio|\bconta\b|account|identifier|\bcpf\b/],
  ["name", /full.?name|\bname\b|\bnome\b/],
];

const NEW_PASSWORD = /new|nova|novo|create|criar|crie|choose|escolha|defina|set.?password|register|cadastr|sign.?up/;
const CONFIRM_PASSWORD = /confirm|repeat|repita|again|novamente|retype|verify|redigite/;
const CURRENT_PASSWORD = /current|old|atual|antiga|existing/;

function labelText(el: Field): string {
  const doc = el.ownerDocument;
  const parts: string[] = [];
  if (el.id) {
    const lbl = doc.querySelector(`label[for="${CSS.escape(el.id)}"]`);
    if (lbl) parts.push(lbl.textContent ?? "");
  }
  const wrapping = el.closest("label");
  if (wrapping) parts.push(wrapping.textContent ?? "");
  const labelledBy = el.getAttribute("aria-labelledby");
  if (labelledBy) {
    for (const id of labelledBy.split(/\s+/)) parts.push(doc.getElementById(id)?.textContent ?? "");
  }
  return parts.join(" ");
}

/** Everything that hints at the field's purpose, lowercased. */
export function hints(el: Field): string {
  return [
    el.getAttribute("name"),
    el.id,
    el.getAttribute("placeholder"),
    el.getAttribute("aria-label"),
    labelText(el),
  ]
    .filter(Boolean)
    .join(" ")
    .toLowerCase();
}

export function isCandidate(el: Element): el is Field {
  if (el instanceof HTMLSelectElement) return !el.disabled;
  if (!(el instanceof HTMLInputElement)) return false;
  return !IGNORED_TYPES.has(el.type) && !el.disabled && !el.readOnly;
}

/** The field's role on its own, before looking at the rest of the form. */
export function classifyField(el: Field): FieldRole | null {
  const tokens = (el.getAttribute("autocomplete") ?? "").toLowerCase().split(/\s+/).filter(Boolean);
  for (const t of tokens.reverse()) {
    if (t === "off" || t === "on") continue;
    const role = AUTOCOMPLETE[t];
    if (role) return role;
  }
  const h = hints(el);
  if (el instanceof HTMLInputElement && el.type === "password") {
    if (CONFIRM_PASSWORD.test(h)) return "confirm-password";
    if (CURRENT_PASSWORD.test(h)) return "current-password";
    if (NEW_PASSWORD.test(h)) return "new-password";
    if (/c[oó]digo|\bcode\b|\bpin\b|cvv|cvc/.test(h)) return HINTS.find(([, re]) => re.test(h))?.[0] ?? null;
    return "current-password";
  }
  if (el instanceof HTMLInputElement && el.type === "email") return "email";
  if (el instanceof HTMLInputElement && el.type === "tel" && !/c[oó]digo|code|otp/.test(h)) return "tel";
  for (const [role, re] of HINTS) {
    if (!re.test(h)) continue;
    // A "code" field is a 2FA code only when it looks like one.
    if (role === "otp" && el instanceof HTMLInputElement) {
      const max = el.maxLength;
      const numeric = el.inputMode === "numeric" || el.type === "number" || el.pattern.includes("\\d");
      if (!(numeric || (max > 0 && max <= 10) || /otp|totp|2fa|mfa|one.?time/.test(h))) continue;
    }
    return role;
  }
  return null;
}

/** The element that holds a field's form: the <form>, or for formless pages the closest ancestor with a password field. */
function rootOf(el: Field): Element {
  return el.form ?? el.closest("[role=form], form") ?? el.ownerDocument.body;
}

function analyze(root: Element, inputs: Field[]): DetectedForm | null {
  const fields: Partial<Record<FieldRole, Field>> = {};
  const passwords: HTMLInputElement[] = [];
  const roles: Array<[Field, FieldRole]> = [];
  for (const el of inputs) {
    const role = classifyField(el);
    if (el instanceof HTMLInputElement && el.type === "password") passwords.push(el);
    if (role) roles.push([el, role]);
  }
  // Password fields read together: two without hints in a form are a new
  // password and its confirmation; a change form has the current one first.
  const pwRoles = passwords.map((p) => roles.find(([el]) => el === p)?.[1] ?? "current-password");
  if (passwords.length >= 2 && !pwRoles.includes("new-password") && !pwRoles.includes("confirm-password")) {
    if (passwords.length === 2) {
      pwRoles[0] = "new-password";
      pwRoles[1] = "confirm-password";
    } else {
      pwRoles[0] = "current-password";
      pwRoles[1] = "new-password";
      pwRoles[2] = "confirm-password";
    }
  }
  if (passwords.length >= 2 && pwRoles[0] === "new-password" && pwRoles[1] === "new-password") pwRoles[1] = "confirm-password";
  passwords.forEach((p, i) => {
    const r = roles.find(([el]) => el === p);
    if (r) r[1] = pwRoles[i];
    else roles.push([p, pwRoles[i]]);
  });
  for (const [el, role] of roles) if (!fields[role]) fields[role] = el;
  // Um "número" fora de um formulário de endereço não é o do endereço.
  if (fields["address-number"] && !fields["address-line1"] && !fields["postal-code"]) delete fields["address-number"];

  // A login's username is the text field right before the password when
  // nothing else names it.
  if (passwords.length > 0 && !fields.username) {
    const first = passwords[0];
    const before = inputs.filter(
      (i) => i instanceof HTMLInputElement && i.type !== "password" && first.compareDocumentPosition(i) & Node.DOCUMENT_POSITION_PRECEDING,
    );
    const guess = (fields.email as Field | undefined) ?? before[before.length - 1];
    if (guess) fields.username = guess;
  }

  let kind: FormKind | null = null;
  if (fields["current-password"] && fields["new-password"]) kind = "change-password";
  else if (fields["new-password"]) kind = "signup";
  else if (fields["current-password"]) kind = "login";
  else if (fields.otp) kind = "2fa";
  else if (fields["cc-number"]) kind = "card";
  else {
    const identity = (["name", "email", "tel", "address-line1", "city", "postal-code", "document", "cpf", "bday"] as FieldRole[]).filter(
      (r) => fields[r],
    );
    if (identity.length >= 2) kind = "identity";
    // A lone username field (step one of two-step logins).
    else if (fields.username && inputs.length <= 3 && /user|login|usu|account|identifier/.test(hints(fields.username))) kind = "login";
  }
  return kind ? { kind, root, fields, passwords } : null;
}

/** All recognizable forms on the page (formless fields are grouped by their root). */
export function detectForms(doc: Document): DetectedForm[] {
  const groups = new Map<Element, Field[]>();
  for (const el of Array.from(doc.querySelectorAll("input, select"))) {
    if (!isCandidate(el)) continue;
    const root = rootOf(el);
    const list = groups.get(root) ?? [];
    list.push(el);
    groups.set(root, list);
  }
  const out: DetectedForm[] = [];
  for (const [root, inputs] of groups) {
    const f = analyze(root, inputs);
    if (f) out.push(f);
  }
  return out;
}

/** The form a field belongs to, and the field's role in it. */
export function formFor(el: Element): { form: DetectedForm; role: FieldRole } | null {
  if (!isCandidate(el)) return null;
  for (const form of detectForms(el.ownerDocument)) {
    for (const [role, field] of Object.entries(form.fields)) {
      if (field === el) return { form, role: role as FieldRole };
    }
    if (el instanceof HTMLInputElement && form.passwords.includes(el)) return { form, role: "confirm-password" };
  }
  return null;
}

/** What the inline menu offers for a field. */
export function menuKind(form: DetectedForm, role: FieldRole): "login" | "new-password" | "totp" | "card" | "identity" | null {
  if (role === "new-password" || role === "confirm-password") return "new-password";
  if (role === "otp") return "totp";
  if (role.startsWith("cc-")) return "card";
  if (role === "current-password") return "login";
  if (role === "username") return form.kind === "login" || form.kind === "change-password" ? "login" : null;
  if (form.kind === "identity" || ["name", "email", "tel", "address-line1", "address-line2", "address-number", "neighborhood", "city", "state", "postal-code", "country", "bday", "cpf", "document"].includes(role)) {
    return "identity";
  }
  return null;
}
