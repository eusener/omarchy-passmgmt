// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { fillCard, fillIdentity, fillLogin, fillNewPassword } from "../src/content/fill";
import { detectForms, formFor, menuKind } from "../src/content/forms";

function load(name: string): Document {
  const html = readFileSync(join(__dirname, "fixtures", name), "utf8");
  return new DOMParser().parseFromString(html, "text/html");
}

function only(doc: Document) {
  const forms = detectForms(doc);
  expect(forms).toHaveLength(1);
  return forms[0];
}

const named = (doc: Document, name: string) => doc.querySelector(`[name="${name}"]`) as HTMLInputElement;

describe("form detection", () => {
  it("finds a login form and ignores search", () => {
    const doc = load("login.html");
    const f = only(doc);
    expect(f.kind).toBe("login");
    expect(f.fields.username).toBe(named(doc, "login"));
    expect(f.fields["current-password"]).toBe(named(doc, "password"));
    expect(menuKind(f, "username")).toBe("login");
  });

  it("finds a login without hints or a <form>", () => {
    const doc = load("login-no-hints.html");
    const f = only(doc);
    expect(f.kind).toBe("login");
    expect(f.fields.username).toBe(named(doc, "f1"));
  });

  it("treats a lone identifier field as step one of a login, but not a newsletter", () => {
    expect(only(load("two-step.html")).kind).toBe("login");
    expect(detectForms(load("newsletter.html"))).toHaveLength(0);
  });

  it("finds a signup with password and confirmation", () => {
    const doc = load("signup.html");
    const f = only(doc);
    expect(f.kind).toBe("signup");
    expect(f.fields["new-password"]).toBe(named(doc, "password"));
    expect(f.fields["confirm-password"]).toBe(named(doc, "password_confirmation"));
    expect(menuKind(f, "new-password")).toBe("new-password");
    expect(menuKind(f, "username")).toBeNull();
  });

  it("finds a password change", () => {
    const doc = load("change-password.html");
    const f = only(doc);
    expect(f.kind).toBe("change-password");
    expect(f.fields["current-password"]).toBe(named(doc, "old_password"));
    expect(f.fields["new-password"]).toBe(named(doc, "new_password"));
    expect(f.fields["confirm-password"]).toBe(named(doc, "confirm_password"));
    expect(f.fields.username).toBe(named(doc, "username"));
  });

  it("finds card fields by name and by autocomplete", () => {
    const doc = load("card.html");
    const f = only(doc);
    expect(f.kind).toBe("card");
    expect(f.fields["cc-name"]).toBe(named(doc, "cardholder"));
    expect(f.fields["cc-number"]).toBe(named(doc, "cardnumber"));
    expect(f.fields["cc-exp-month"]).toBe(named(doc, "exp-month"));
    expect(f.fields["cc-exp-year"]).toBe(named(doc, "exp-year"));
    expect(f.fields["cc-csc"]).toBe(named(doc, "cvc"));
    expect(menuKind(f, "cc-number")).toBe("card");
    const auto = only(load("card-autocomplete.html"));
    expect(auto.kind).toBe("card");
    expect(auto.fields["cc-exp"]).toBeDefined();
  });

  it("finds a Brazilian address form", () => {
    const doc = load("identity.html");
    const f = only(doc);
    expect(f.kind).toBe("identity");
    expect(f.fields.name).toBe(named(doc, "nome"));
    expect(f.fields.cpf).toBe(named(doc, "cpf"));
    expect(f.fields["address-number"]).toBe(named(doc, "numero"));
    expect(f.fields.neighborhood).toBe(named(doc, "bairro"));
    expect(f.fields.bday).toBe(named(doc, "nascimento"));
    expect(f.fields.tel).toBe(named(doc, "celular"));
    expect(f.fields["postal-code"]).toBe(named(doc, "cep"));
    expect(f.fields["address-line1"]).toBe(named(doc, "logradouro"));
    expect(f.fields["address-line2"]).toBe(named(doc, "complemento"));
    expect(f.fields.city).toBe(named(doc, "cidade"));
    expect(f.fields.state).toBe(doc.querySelector('[name="uf"]'));
  });

  it("finds 2FA code fields", () => {
    const doc = load("two-factor.html");
    expect(only(doc).kind).toBe("2fa");
    expect(formFor(named(doc, "app_otp"))?.role).toBe("otp");
    expect(only(load("two-factor-plain.html")).kind).toBe("2fa");
  });
});

describe("filling", () => {
  it("fills login fields and fires input events", () => {
    const doc = load("login.html");
    const f = only(doc);
    let events = 0;
    f.fields.username!.addEventListener("input", () => events++);
    fillLogin(f, { username: "ana", password: "segredo" });
    expect(named(doc, "login").value).toBe("ana");
    expect(named(doc, "password").value).toBe("segredo");
    expect(events).toBe(1);
  });

  it("puts a generated password in the new field and its confirmation only", () => {
    const doc = load("change-password.html");
    fillNewPassword(only(doc), "gerada-123");
    expect(named(doc, "old_password").value).toBe("");
    expect(named(doc, "new_password").value).toBe("gerada-123");
    expect(named(doc, "confirm_password").value).toBe("gerada-123");
  });

  it("fills cards with selects and a short expiry", () => {
    const doc = load("card.html");
    fillCard(only(doc), { holder: "ANA S", number: "4111 1111 1111 1234", exp_month: "8", exp_year: "2030", cvv: "123" });
    expect(named(doc, "cardnumber").value).toBe("4111111111111234");
    expect((doc.querySelector('[name="exp-month"]') as HTMLSelectElement).value).toBe("08");
    expect((doc.querySelector('[name="exp-year"]') as HTMLSelectElement).value).toBe("2030");
    expect(named(doc, "cvc").value).toBe("123");
    const auto = load("card-autocomplete.html");
    fillCard(only(auto), { holder: "", number: "4111", exp_month: "08", exp_year: "2030", cvv: "1" });
    expect(named(auto, "b").value).toBe("08/30");
  });

  it("keeps a lone number field out of non-address forms", () => {
    document.body.innerHTML = `<form><label>Nome <input name="nome"></label><label>E-mail <input type="email" name="email"></label>
      <label>Número da sorte <input name="numero"></label></form>`;
    const f = detectForms(document)[0];
    expect(f.fields["address-number"]).toBeUndefined();
  });

  it("sends the CPF, or the other document, to a generic document field", () => {
    document.body.innerHTML = `<form><label>Nome <input name="nome"></label><label>E-mail <input type="email" name="email"></label>
      <label>Documento <input name="documento"></label></form>`;
    const f = detectForms(document)[0];
    fillIdentity(f, { full_name: "Ana", cpf: "529.982.247-25" });
    expect((document.querySelector('[name="documento"]') as HTMLInputElement).value).toBe("529.982.247-25");
    fillIdentity(f, { full_name: "Ana", other_document: "MG-12.345.678" });
    expect((document.querySelector('[name="documento"]') as HTMLInputElement).value).toBe("MG-12.345.678");
  });

  it("fills an identity", () => {
    const doc = load("identity.html");
    fillIdentity(only(doc), { full_name: "Ana Souza", postal_code: "01310-100", state: "RJ", city: "Rio",
                              cpf: "529.982.247-25", address_number: "1000", neighborhood: "Bela Vista", birth_date: "1990-01-31" });
    expect(named(doc, "nome").value).toBe("Ana Souza");
    expect(named(doc, "cpf").value).toBe("529.982.247-25");
    expect(named(doc, "numero").value).toBe("1000");
    expect(named(doc, "bairro").value).toBe("Bela Vista");
    expect(named(doc, "nascimento").value).toBe("31/01/1990");
    expect(named(doc, "cep").value).toBe("01310-100");
    expect((doc.querySelector('[name="uf"]') as HTMLSelectElement).value).toBe("RJ");
  });
});
