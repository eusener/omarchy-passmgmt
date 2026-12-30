//! O ícone e a cor de cada item, pelo contexto dele. Só palavras e imagens
//! embutidas: nada aqui consulta a rede, e não há logotipos.

use std::borrow::Cow;

use gpui_kit::{AssetSource, Result, SharedString};

/// Um matiz: texto e fundo, no claro e no escuro (RRGGBBAA).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hue {
    pub light: (u32, u32),
    pub dark: (u32, u32),
}

pub const HUES: [Hue; 7] = [
    Hue { light: (0x1d4ed8ff, 0xdbeafeff), dark: (0x93c5fdff, 0x1e3a8a66) },
    Hue { light: (0x15803dff, 0xdcfce7ff), dark: (0x86efacff, 0x14532d66) },
    Hue { light: (0x7e22ceff, 0xf3e8ffff), dark: (0xd8b4feff, 0x581c8766) },
    Hue { light: (0xa16207ff, 0xfef9c3ff), dark: (0xfde047ff, 0x713f1266) },
    Hue { light: (0x0e7490ff, 0xcffafeff), dark: (0x67e8f9ff, 0x164e6366) },
    Hue { light: (0xbe123cff, 0xffe4e6ff), dark: (0xfda4afff, 0x88133766) },
    Hue { light: (0x404040ff, 0xf0f0f0ff), dark: (0xd4d4d4ff, 0x262626ff) },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemIcon {
    /// Nome do SVG em `icons/`.
    pub name: &'static str,
    pub hue: Hue,
}

/// Ícone, matiz e as palavras do título ou do site que levam a ele.
const RULES: [(&str, usize, &str); 31] = [
    // Cripto
    ("bitcoin", 3, "bitcoin cripto crypto binance coinbase ethereum mercadobitcoin"),
    // Banco e finanças
    ("landmark", 1, "banco bank nubank itau bradesco santander caixa inter paypal picpay wise invest corretora"),
    // Governo e documentos
    ("scale", 0, "gov receita detran cartorio inss tribunal justica"),
    // Desenvolvimento
    ("code", 2, "github gitlab bitbucket docker npm crates stackoverflow jira vercel dev"),
    // Servidores
    ("server", 4, "servidor server homelab vps ssh nas proxmox hetzner digitalocean"),
    // Bancos de dados
    ("database", 4, "postgres mysql mongodb redis database supabase"),
    // Rede e roteador
    ("router", 4, "roteador router modem mikrotik unifi firewall"),
    // Inteligência artificial
    ("sparkles", 2, "claude anthropic openai chatgpt gemini huggingface"),
    // Trabalho
    ("briefcase", 0, "linkedin trabalho vaga gupy indeed slack notion trello escritorio"),
    // E-mail
    ("mail", 5, "gmail email e-mail outlook proton mail correio"),
    // Conversas e redes
    ("message-circle", 0, "whatsapp telegram discord instagram facebook twitter reddit mastodon tiktok"),
    // Vídeo e streaming
    ("play", 5, "streaming netflix youtube disney hbo globoplay prime twitch tv"),
    // Música
    ("music", 1, "spotify deezer musica music soundcloud"),
    // Jogos
    ("gamepad-2", 2, "jogo jogos game games steam playstation xbox nintendo epic"),
    // Fotografia
    ("camera", 4, "foto fotos fotografia photo camera flickr"),
    // Design
    ("palette", 5, "figma canva adobe design dribbble"),
    // Nuvem e arquivos
    ("cloud", 0, "nuvem cloud drive dropbox icloud onedrive nextcloud aws azure"),
    // Comida
    ("utensils", 3, "ifood restaurante comida rappi pizza supermercado"),
    // Compras
    ("shopping-bag", 3, "loja shop amazon mercadolivre shopee magalu aliexpress ebay compras"),
    // Entregas
    ("package", 3, "correios entrega fedex dhl transportadora"),
    // Viagem
    ("plane", 4, "viagem latam gol azul airbnb booking hotel decolar passagem"),
    // Carro e transporte
    ("car", 6, "uber carro 99 estacionamento seguro pedagio"),
    // Saúde
    ("heart-pulse", 5, "saude hospital plano unimed farmacia clinica medico"),
    // Academia
    ("dumbbell", 3, "academia gym treino smartfit strava"),
    // Pets
    ("paw-print", 3, "pet veterinario cachorro gato petz"),
    // Estudos
    ("graduation-cap", 0, "escola faculdade universidade curso udemy coursera alura"),
    // Leitura e notícias
    ("newspaper", 6, "jornal noticia noticias folha estadao medium kindle livro"),
    // Eventos
    ("ticket", 2, "ingresso ingressos cinema show evento sympla"),
    // Contas da casa
    ("zap", 3, "energia luz agua gas enel sabesp condominio"),
    // Telefonia
    ("smartphone", 2, "vivo claro tim operadora celular telefone"),
    // Alarme e segurança
    ("bell-ring", 5, "alarme alarm portao camera-ip cofre"),
];

const KINDS: [(&str, &str, usize); 6] = [
    ("login", "key-round", 6),
    ("card", "credit-card", 1),
    ("note", "file-text", 6),
    ("identity", "id-card", 0),
    ("wifi", "wifi", 4),
    ("ssh", "terminal", 6),
];

const VAULTS: [(&str, &str); 4] = [
    ("user", "pessoal personal meu"),
    ("users", "familia family"),
    ("briefcase", "trabalho work empresa"),
    ("house", "casa home"),
];

fn plain(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        c => c,
    }
}

/// Sem acentos nem maiúsculas, para comparar e ordenar.
pub fn fold(text: &str) -> String {
    // Um acento separado da letra (U+0300 a U+036F) some.
    text.to_lowercase().chars().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).map(plain).collect()
}

/// As palavras inteiras do texto. Inteiras, para "golfe" não virar a companhia
/// aérea.
fn words(text: &str) -> Vec<String> {
    let text = fold(text);
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-')).filter(|w| !w.is_empty()).map(Into::into).collect()
}

/// A primeira palavra do texto que alguma regra conhece decide.
fn rule(text: &str) -> Option<ItemIcon> {
    words(text).iter().find_map(|word| {
        let (name, hue, _) = RULES.iter().find(|(_, _, known)| known.split(' ').any(|k| k == word))?;
        Some(ItemIcon { name, hue: HUES[*hue] })
    })
}

/// O título decide; sem palavra conhecida, o site; sem nenhuma, o tipo. Cartões,
/// identidades e redes Wi-Fi são sempre pelo tipo.
pub fn for_item(kind: &str, title: &str, site: &str) -> ItemIcon {
    // Os nomes do daemon; documento e passkey usam os dos parentes mais próximos.
    let kind = match kind {
        "secure_note" | "document" => "note",
        "wifi_network" => "wifi",
        "ssh_key" => "ssh",
        "passkey" => "login",
        kind => kind,
    };
    let by_context = matches!(kind, "login" | "note" | "ssh").then(|| rule(title).or_else(|| rule(site))).flatten();
    by_context.unwrap_or_else(|| {
        let (_, name, hue) = KINDS.iter().find(|(k, ..)| *k == kind).unwrap_or(&KINDS[0]);
        ItemIcon { name, hue: HUES[*hue] }
    })
}

pub fn for_vault(name: &str) -> &'static str {
    let words = words(name);
    let known = |w: &&str| words.iter().any(|x| x == w);
    VAULTS.iter().find(|(_, list)| list.split(' ').any(|w| known(&w))).map_or("key-round", |(icon, _)| icon)
}

/// Caminho do ícone nos recursos do app.
pub fn path(name: &str) -> SharedString {
    format!("omapasswd/{name}.svg").into()
}

const SVGS: &[(&str, &[u8])] = &[
    ("archive", include_bytes!("../icons/archive.svg")),
    ("bell-ring", include_bytes!("../icons/bell-ring.svg")),
    ("bitcoin", include_bytes!("../icons/bitcoin.svg")),
    ("briefcase", include_bytes!("../icons/briefcase.svg")),
    ("camera", include_bytes!("../icons/camera.svg")),
    ("car", include_bytes!("../icons/car.svg")),
    ("check", include_bytes!("../icons/check.svg")),
    ("chevron-down", include_bytes!("../icons/chevron-down.svg")),
    ("cloud", include_bytes!("../icons/cloud.svg")),
    ("code", include_bytes!("../icons/code.svg")),
    ("copy", include_bytes!("../icons/copy.svg")),
    ("credit-card", include_bytes!("../icons/credit-card.svg")),
    ("database", include_bytes!("../icons/database.svg")),
    ("dices", include_bytes!("../icons/dices.svg")),
    ("dumbbell", include_bytes!("../icons/dumbbell.svg")),
    ("external-link", include_bytes!("../icons/external-link.svg")),
    ("eye", include_bytes!("../icons/eye.svg")),
    ("eye-off", include_bytes!("../icons/eye-off.svg")),
    ("file-text", include_bytes!("../icons/file-text.svg")),
    ("gamepad-2", include_bytes!("../icons/gamepad-2.svg")),
    ("fingerprint", include_bytes!("../icons/fingerprint.svg")),
    ("graduation-cap", include_bytes!("../icons/graduation-cap.svg")),
    ("heart-pulse", include_bytes!("../icons/heart-pulse.svg")),
    ("house", include_bytes!("../icons/house.svg")),
    ("id-card", include_bytes!("../icons/id-card.svg")),
    ("key-round", include_bytes!("../icons/key-round.svg")),
    ("landmark", include_bytes!("../icons/landmark.svg")),
    ("layout-grid", include_bytes!("../icons/layout-grid.svg")),
    ("lock", include_bytes!("../icons/lock.svg")),
    ("mail", include_bytes!("../icons/mail.svg")),
    ("message-circle", include_bytes!("../icons/message-circle.svg")),
    ("music", include_bytes!("../icons/music.svg")),
    ("newspaper", include_bytes!("../icons/newspaper.svg")),
    ("package", include_bytes!("../icons/package.svg")),
    ("palette", include_bytes!("../icons/palette.svg")),
    ("paperclip", include_bytes!("../icons/paperclip.svg")),
    ("paw-print", include_bytes!("../icons/paw-print.svg")),
    ("pencil", include_bytes!("../icons/pencil.svg")),
    ("plane", include_bytes!("../icons/plane.svg")),
    ("play", include_bytes!("../icons/play.svg")),
    ("plus", include_bytes!("../icons/plus.svg")),
    ("refresh-cw", include_bytes!("../icons/refresh-cw.svg")),
    ("router", include_bytes!("../icons/router.svg")),
    ("scale", include_bytes!("../icons/scale.svg")),
    ("search", include_bytes!("../icons/search.svg")),
    ("server", include_bytes!("../icons/server.svg")),
    ("settings", include_bytes!("../icons/settings.svg")),
    ("shield", include_bytes!("../icons/shield.svg")),
    ("shield-check", include_bytes!("../icons/shield-check.svg")),
    ("shopping-bag", include_bytes!("../icons/shopping-bag.svg")),
    ("smartphone", include_bytes!("../icons/smartphone.svg")),
    ("sparkles", include_bytes!("../icons/sparkles.svg")),
    ("star", include_bytes!("../icons/star.svg")),
    ("star-filled", include_bytes!("../icons/star-filled.svg")),
    ("terminal", include_bytes!("../icons/terminal.svg")),
    ("ticket", include_bytes!("../icons/ticket.svg")),
    ("trash", include_bytes!("../icons/trash.svg")),
    ("triangle-alert", include_bytes!("../icons/triangle-alert.svg")),
    ("user", include_bytes!("../icons/user.svg")),
    ("users", include_bytes!("../icons/users.svg")),
    ("utensils", include_bytes!("../icons/utensils.svg")),
    ("vault", include_bytes!("../icons/vault.svg")),
    ("wifi", include_bytes!("../icons/wifi.svg")),
    ("x", include_bytes!("../icons/x.svg")),
    ("zap", include_bytes!("../icons/zap.svg")),
];

/// Os ícones do app, com os da biblioteca por trás.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(name) = path.strip_prefix("omapasswd/").and_then(|p| p.strip_suffix(".svg")) {
            return Ok(SVGS.iter().find(|(n, _)| *n == name).map(|(_, svg)| Cow::Borrowed(*svg)));
        }
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        gpui_kit::assets::Assets.list(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_context_chooses_the_icon() {
        let name = |kind, title, site| for_item(kind, title, site).name;
        assert_eq!(name("secure_note", "Alarme do escritório", ""), "bell-ring");
        assert_eq!(name("login", "Conta da Ana", "github.com"), "code");
        assert_eq!(name("login", "ITAÚ", ""), "landmark");
        assert_eq!(name("login", "ITAU\u{301}", ""), "landmark", "acento separado da letra");
        assert_eq!(name("login", "Conta da Ana", "exemplo.com"), "key-round");
        assert_eq!(name("login", "Clube de golfe", ""), "key-round", "só palavras inteiras");
        assert_eq!(name("login", "GitHub", "netflix.com"), "code", "o título vem antes do site");
        assert_eq!(name("ssh_key", "Homelab", ""), "server");
    }

    #[test]
    fn some_kinds_always_use_their_own_icon() {
        assert_eq!(for_item("card", "Banco Nubank", "").name, "credit-card");
        assert_eq!(for_item("identity", "Trabalho", "").name, "id-card");
        assert_eq!(for_item("wifi_network", "Academia", "").name, "wifi");
        assert_eq!(for_item("algo novo", "x", "").name, "key-round");
    }

    #[test]
    fn vaults_have_icons_too() {
        assert_eq!(for_vault("Família"), "users");
        assert_eq!(for_vault("Trabalho"), "briefcase");
        assert_eq!(for_vault("Qualquer"), "key-round");
    }

    #[test]
    fn every_icon_is_embedded_and_no_word_repeats() {
        let used = RULES.iter().map(|r| r.0).chain(KINDS.iter().map(|k| k.1)).chain(VAULTS.iter().map(|v| v.0));
        for name in used.chain(["key-round"]) {
            assert!(Assets.load(&path(name)).unwrap().is_some(), "{name}");
        }
        let mut all: Vec<&str> = RULES.iter().flat_map(|r| r.2.split(' ')).collect();
        let total = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), total);
    }
}
