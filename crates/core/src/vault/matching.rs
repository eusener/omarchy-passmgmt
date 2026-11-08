//! Correspondência entre um item e a página onde a extensão quer preencher.
//!
//! A URL que chega é a do frame que fez o pedido, tirada pelo navegador
//! (`sender.url`), nunca informada pela página. Regras:
//!
//! - Logins correspondem pelo domínio registrável (eTLD+1, pela Public Suffix
//!   List embutida), ou pelo host exato quando o item pede.
//! - Códigos TOTP exigem o host exato de uma URL do login por padrão.
//! - IPs e nomes sem sufixo público (`192.168.0.1`, `nas.local`) só
//!   correspondem pelo host exato.
//! - Fora de HTTPS, só `localhost` passa; os demais exigem "permitir HTTP" no
//!   item, e a sugestão vem com aviso.

use reqwest::Url;

use super::item::LoginUrl;

/// Uma correspondência aceita.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Match {
    /// Página sem HTTPS (aceita pela opção do item): avisar.
    pub insecure: bool,
}

/// A página, já interpretada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub scheme: String,
    pub host: String,
    pub port: Option<u16>,
}

impl Page {
    pub fn parse(url: &str) -> Option<Page> {
        let u = Url::parse(url).ok()?;
        if !matches!(u.scheme(), "https" | "http") {
            return None;
        }
        Some(Page { scheme: u.scheme().to_owned(), host: u.host_str()?.to_ascii_lowercase(), port: u.port() })
    }

    fn is_local(&self) -> bool {
        matches!(self.host.as_str(), "localhost" | "127.0.0.1" | "[::1]") || self.host.ends_with(".localhost")
    }

    /// Domínio registrável, ou o próprio host para IPs e nomes sem sufixo público.
    pub fn site(&self) -> String {
        registrable(&self.host).unwrap_or_else(|| self.host.clone())
    }
}

/// eTLD+1 de um host, se ele tiver um sufixo público conhecido.
pub fn registrable(host: &str) -> Option<String> {
    let host = host.trim_end_matches('.');
    if host.parse::<std::net::IpAddr>().is_ok() || host.starts_with('[') {
        return None;
    }
    let domain = psl::domain(host.as_bytes())?;
    // Sufixos desconhecidos (a regra "*" da PSL) não valem para nomes de uma
    // parte só da rede local, como "nas" ou "roteador".
    if !domain.suffix().is_known() && !host.contains('.') {
        return None;
    }
    std::str::from_utf8(domain.as_bytes()).ok().map(str::to_owned)
}

fn item_page(url: &str) -> Option<Page> {
    if url.contains("://") { Page::parse(url) } else { Page::parse(&format!("https://{url}")) }
}

/// O login (por uma das URLs dele) corresponde à página?
pub fn login_matches(urls: &[LoginUrl], page_url: &str, exact_by_default: bool) -> Option<Match> {
    let page = Page::parse(page_url)?;
    urls.iter().find_map(|u| url_matches(u, &page, exact_by_default))
}

fn url_matches(u: &LoginUrl, page: &Page, exact_by_default: bool) -> Option<Match> {
    let item = item_page(&u.url)?;
    let insecure = page.scheme != "https" && !page.is_local();
    if insecure && !u.allow_http {
        return None;
    }
    let exact = u.exact_host || exact_by_default || registrable(&page.host).is_none();
    let same = if exact {
        item.host == page.host && (item.port.is_none() || item.port == page.port)
    } else {
        registrable(&item.host).is_some_and(|d| d == page.site())
    };
    same.then_some(Match { insecure })
}

/// Cartões e identidades não têm URL: valem em qualquer página com HTTPS
/// (ou `localhost`); o cartão ainda pede confirmação numa janela da extensão.
pub fn secure_page(page_url: &str) -> bool {
    Page::parse(page_url).is_some_and(|p| p.scheme == "https" || p.is_local())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(u: &str) -> LoginUrl {
        LoginUrl { url: u.into(), exact_host: false, allow_http: false }
    }

    #[test]
    fn registrable_domain_matching() {
        let gh = [url("https://github.com")];
        assert!(login_matches(&gh, "https://github.com/login", false).is_some());
        assert!(login_matches(&gh, "https://gist.github.com/", false).is_some(), "mesmo eTLD+1");
        assert!(login_matches(&gh, "https://github.com.login-seguro.example/login", false).is_none());
        assert!(login_matches(&gh, "https://githubb.com/", false).is_none());
        assert!(login_matches(&[url("github.com")], "https://github.com/", false).is_some(), "sem esquema");
        // Sufixo público com vários níveis: usuários diferentes do github.io.
        let pages = [url("https://ana.github.io")];
        assert!(login_matches(&pages, "https://bia.github.io/", false).is_none());
        let uk = [url("https://www.banco.co.uk")];
        assert!(login_matches(&uk, "https://login.banco.co.uk", false).is_some());
        assert!(login_matches(&uk, "https://outro.co.uk", false).is_none());
    }

    #[test]
    fn exact_host_per_item_and_by_default() {
        let exact = [LoginUrl { url: "https://login.exemplo.com".into(), exact_host: true, allow_http: false }];
        assert!(login_matches(&exact, "https://login.exemplo.com/entrar", false).is_some());
        assert!(login_matches(&exact, "https://blog.exemplo.com/", false).is_none());
        // TOTP: host exato por padrão.
        let plain = [url("https://login.exemplo.com")];
        assert!(login_matches(&plain, "https://blog.exemplo.com/", true).is_none());
        assert!(login_matches(&plain, "https://login.exemplo.com/2fa", true).is_some());
    }

    #[test]
    fn iframe_is_judged_by_its_own_url() {
        // Formulário num iframe de outro domínio dentro de uma página do banco:
        // o que vale é a URL do frame.
        let bank = [url("https://banco.com.br")];
        assert!(login_matches(&bank, "https://auth.banco.com.br/frame", false).is_some());
        assert!(login_matches(&bank, "https://anuncios.example/frame", false).is_none());
    }

    #[test]
    fn http_only_with_the_item_option_and_with_a_warning() {
        let router = [url("http://192.168.0.1")];
        assert!(login_matches(&router, "http://192.168.0.1/", false).is_none());
        let allowed = [LoginUrl { url: "http://192.168.0.1".into(), exact_host: false, allow_http: true }];
        assert_eq!(login_matches(&allowed, "http://192.168.0.1/", false), Some(Match { insecure: true }));
        // IP só pelo host exato.
        assert!(login_matches(&allowed, "http://192.168.0.2/", false).is_none());
        // localhost sem HTTPS não pede a opção.
        assert_eq!(
            login_matches(&[url("http://localhost:8080")], "http://localhost:8080/", false),
            Some(Match { insecure: false })
        );
        assert!(login_matches(&[url("https://github.com")], "http://github.com/", false).is_none());
        assert!(login_matches(&[url("https://github.com")], "ftp://github.com/", false).is_none());
        assert!(secure_page("https://loja.example/checkout"));
        assert!(!secure_page("http://loja.example/checkout"));
    }
}
