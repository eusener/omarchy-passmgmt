// Writing values into page fields the way a person typing would: through the
// native value setter (so React and friends notice) and with input/change events.

import type { DetectedForm, Field, FieldRole } from "./forms";

export function setValue(el: Field, value: string): void {
  if (el instanceof HTMLSelectElement) {
    const wanted = value.toLowerCase();
    const option = Array.from(el.options).find(
      (o) => o.value.toLowerCase() === wanted || o.text.trim().toLowerCase() === wanted || Number(o.value) === Number(value),
    );
    if (!option) return;
    el.value = option.value;
  } else {
    const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set;
    el.focus();
    if (setter) setter.call(el, value);
    else el.value = value;
  }
  el.dispatchEvent(new Event("input", { bubbles: true }));
  el.dispatchEvent(new Event("change", { bubbles: true }));
}

export interface LoginValues {
  username?: string;
  password?: string;
}

export function fillLogin(form: DetectedForm, v: LoginValues): void {
  if (v.username && form.fields.username) setValue(form.fields.username, v.username);
  const pw = form.fields["current-password"] ?? form.passwords[0];
  if (v.password && pw) setValue(pw, v.password);
}

/** A generated password goes into the new field and its confirmation. */
export function fillNewPassword(form: DetectedForm, password: string): void {
  const targets = [form.fields["new-password"], form.fields["confirm-password"]].filter(Boolean) as Field[];
  for (const el of targets.length ? targets : form.passwords) setValue(el, password);
}

export interface CardValues {
  holder: string;
  number: string;
  exp_month: string;
  exp_year: string;
  cvv: string;
}

function expiryText(el: Field, month: string, year: string): string {
  const h = `${el.getAttribute("placeholder") ?? ""} ${el.getAttribute("maxlength") ?? ""}`.toLowerCase();
  const short = /yy\b|aa\b|\b5\b/.test(h) && !/yyyy|aaaa/.test(h);
  return `${month.padStart(2, "0")}/${short ? year.slice(-2) : year}`;
}

export function fillCard(form: DetectedForm, v: CardValues): void {
  const f = form.fields;
  if (f["cc-name"]) setValue(f["cc-name"], v.holder);
  if (f["cc-number"]) setValue(f["cc-number"], v.number.replace(/\s+/g, ""));
  if (f["cc-exp"]) setValue(f["cc-exp"], expiryText(f["cc-exp"], v.exp_month, v.exp_year));
  if (f["cc-exp-month"]) setValue(f["cc-exp-month"], v.exp_month.padStart(2, "0"));
  if (f["cc-exp-year"]) {
    const el = f["cc-exp-year"];
    const twoDigits = el instanceof HTMLInputElement && el.maxLength === 2;
    setValue(el, twoDigits ? v.exp_year.slice(-2) : v.exp_year);
  }
  if (f["cc-csc"]) setValue(f["cc-csc"], v.cvv);
}

const IDENTITY: Array<[FieldRole, string]> = [
  ["name", "full_name"],
  ["email", "email"],
  ["tel", "phone"],
  ["address-line1", "address_line1"],
  ["address-line2", "address_line2"],
  ["city", "city"],
  ["state", "state"],
  ["postal-code", "postal_code"],
  ["country", "country"],
  ["bday", "birth_date"],
  ["cpf", "cpf"],
  ["address-number", "address_number"],
  ["neighborhood", "neighborhood"],
];

export function fillIdentity(form: DetectedForm, v: Record<string, string>): void {
  for (const [role, key] of IDENTITY) {
    const el = form.fields[role];
    if (!el || !v[key]) continue;
    // Data guardada AAAA-MM-DD: um campo de texto recebe DD/MM/AAAA.
    const iso = role === "bday" && /^\d{4}-\d{2}-\d{2}$/.test(v[key]);
    const text = iso && !(el instanceof HTMLInputElement && el.type === "date");
    setValue(el, text ? v[key].split("-").reverse().join("/") : v[key]);
  }
  // Campo de documento genérico: o CPF, ou sem ele o outro documento.
  const doc = form.fields.document;
  const value = v.cpf || v.other_document || v.document_number;
  if (doc && value && doc !== form.fields.cpf) setValue(doc, value);
}
