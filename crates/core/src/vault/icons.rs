//! O ícone e a cor de cada item, pelo contexto dele. Só palavras: nada aqui
//! consulta a rede, e não há marcas nos desenhos. Os vetores estão em
//! `tests/fixtures/icons.json`.

use super::item::ItemKind;

/// O desenho, com o nome do SVG do Lucide.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Symbol {
    Bitcoin,
    Landmark,
    Scale,
    Code,
    Server,
    Database,
    Router,
    Sparkles,
    Briefcase,
    Mail,
    MessageCircle,
    Play,
    Music,
    Gamepad2,
    Camera,
    Palette,
    Cloud,
    Utensils,
    ShoppingBag,
    Package,
    Plane,
    Car,
    HeartPulse,
    Dumbbell,
    PawPrint,
    GraduationCap,
    Newspaper,
    Ticket,
    Zap,
    Smartphone,
    BellRing,
    KeyRound,
    CreditCard,
    FileText,
    IdCard,
    Wifi,
    Terminal,
}

impl Symbol {
    /// O nome do SVG no Lucide.
    pub fn name(self) -> &'static str {
        match self {
            Self::Bitcoin => "bitcoin",
            Self::Landmark => "landmark",
            Self::Scale => "scale",
            Self::Code => "code",
            Self::Server => "server",
            Self::Database => "database",
            Self::Router => "router",
            Self::Sparkles => "sparkles",
            Self::Briefcase => "briefcase",
            Self::Mail => "mail",
            Self::MessageCircle => "message-circle",
            Self::Play => "play",
            Self::Music => "music",
            Self::Gamepad2 => "gamepad-2",
            Self::Camera => "camera",
            Self::Palette => "palette",
            Self::Cloud => "cloud",
            Self::Utensils => "utensils",
            Self::ShoppingBag => "shopping-bag",
            Self::Package => "package",
            Self::Plane => "plane",
            Self::Car => "car",
            Self::HeartPulse => "heart-pulse",
            Self::Dumbbell => "dumbbell",
            Self::PawPrint => "paw-print",
            Self::GraduationCap => "graduation-cap",
            Self::Newspaper => "newspaper",
            Self::Ticket => "ticket",
            Self::Zap => "zap",
            Self::Smartphone => "smartphone",
            Self::BellRing => "bell-ring",
            Self::KeyRound => "key-round",
            Self::CreditCard => "credit-card",
            Self::FileText => "file-text",
            Self::IdCard => "id-card",
            Self::Wifi => "wifi",
            Self::Terminal => "terminal",
        }
    }
}

/// O matiz. As cores de cada um são da interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hue {
    Blue,
    Green,
    Purple,
    Yellow,
    Cyan,
    Red,
    Neutral,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemIcon {
    pub symbol: Symbol,
    pub hue: Hue,
}

/// Desenho, matiz e as palavras do título ou do site que levam a eles.
const RULES: [(Symbol, Hue, &str); 31] = [
    // Cripto
    (Symbol::Bitcoin, Hue::Yellow, "bitcoin cripto crypto binance coinbase ethereum mercadobitcoin"),
    // Banco e finanças
    (
        Symbol::Landmark,
        Hue::Green,
        "banco bank nubank itau bradesco santander caixa inter paypal picpay wise invest corretora",
    ),
    // Governo e documentos
    (Symbol::Scale, Hue::Blue, "gov receita detran cartorio inss tribunal justica"),
    // Desenvolvimento
    (Symbol::Code, Hue::Purple, "github gitlab bitbucket docker npm crates stackoverflow jira vercel dev"),
    // Servidores
    (Symbol::Server, Hue::Cyan, "servidor server homelab vps ssh nas proxmox hetzner digitalocean"),
    // Bancos de dados
    (Symbol::Database, Hue::Cyan, "postgres mysql mongodb redis database supabase"),
    // Rede e roteador
    (Symbol::Router, Hue::Cyan, "roteador router modem mikrotik unifi firewall"),
    // Inteligência artificial
    (Symbol::Sparkles, Hue::Purple, "claude anthropic openai chatgpt gemini huggingface"),
    // Trabalho
    (Symbol::Briefcase, Hue::Blue, "linkedin trabalho vaga gupy indeed slack notion trello escritorio"),
    // E-mail
    (Symbol::Mail, Hue::Red, "gmail email e-mail outlook proton mail correio"),
    // Conversas e redes
    (Symbol::MessageCircle, Hue::Blue, "whatsapp telegram discord instagram facebook twitter reddit mastodon tiktok"),
    // Vídeo e streaming
    (Symbol::Play, Hue::Red, "streaming netflix youtube disney hbo globoplay prime twitch tv"),
    // Música
    (Symbol::Music, Hue::Green, "spotify deezer musica music soundcloud"),
    // Jogos
    (Symbol::Gamepad2, Hue::Purple, "jogo jogos game games steam playstation xbox nintendo epic"),
    // Fotografia
    (Symbol::Camera, Hue::Cyan, "foto fotos fotografia photo camera flickr"),
    // Design
    (Symbol::Palette, Hue::Red, "figma canva adobe design dribbble"),
    // Nuvem e arquivos
    (Symbol::Cloud, Hue::Blue, "nuvem cloud drive dropbox icloud onedrive nextcloud aws azure"),
    // Comida
    (Symbol::Utensils, Hue::Yellow, "ifood restaurante comida rappi pizza supermercado"),
    // Compras
    (Symbol::ShoppingBag, Hue::Yellow, "loja shop amazon mercadolivre shopee magalu aliexpress ebay compras"),
    // Entregas
    (Symbol::Package, Hue::Yellow, "correios entrega fedex dhl transportadora"),
    // Viagem
    (Symbol::Plane, Hue::Cyan, "viagem latam gol azul airbnb booking hotel decolar passagem"),
    // Carro e transporte
    (Symbol::Car, Hue::Neutral, "uber carro 99 estacionamento seguro pedagio"),
    // Saúde
    (Symbol::HeartPulse, Hue::Red, "saude hospital plano unimed farmacia clinica medico"),
    // Academia
    (Symbol::Dumbbell, Hue::Yellow, "academia gym treino smartfit strava"),
    // Pets
    (Symbol::PawPrint, Hue::Yellow, "pet veterinario cachorro gato petz"),
    // Estudos
    (Symbol::GraduationCap, Hue::Blue, "escola faculdade universidade curso udemy coursera alura"),
    // Leitura e notícias
    (Symbol::Newspaper, Hue::Neutral, "jornal noticia noticias folha estadao medium kindle livro"),
    // Eventos
    (Symbol::Ticket, Hue::Purple, "ingresso ingressos cinema show evento sympla"),
    // Contas da casa
    (Symbol::Zap, Hue::Yellow, "energia luz agua gas enel sabesp condominio"),
    // Telefonia
    (Symbol::Smartphone, Hue::Purple, "vivo claro tim operadora celular telefone"),
    // Alarme e segurança
    (Symbol::BellRing, Hue::Red, "alarme alarm portao camera-ip cofre"),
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

/// Sem acentos nem maiúsculas. Um acento separado da letra (U+0300 a U+036F) some.
fn fold(text: &str) -> String {
    text.to_lowercase().chars().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).map(plain).collect()
}

/// A primeira palavra do texto que alguma regra conhece decide. Só palavras
/// inteiras, para "golfe" não virar a companhia aérea.
fn rule(text: &str) -> Option<ItemIcon> {
    let text = fold(text);
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-')).filter(|w| !w.is_empty()).find_map(|word| {
        let (symbol, hue, _) = RULES.iter().find(|(_, _, known)| known.split(' ').any(|k| k == word))?;
        Some(ItemIcon { symbol: *symbol, hue: *hue })
    })
}

/// O título decide; sem palavra conhecida, o site; sem nenhuma, o tipo.
/// Cartões, identidades e redes Wi-Fi são sempre pelo tipo.
pub fn for_item(kind: ItemKind, title: &str, site: &str) -> ItemIcon {
    let (symbol, hue, by_context) = match kind {
        ItemKind::Login | ItemKind::Passkey => (Symbol::KeyRound, Hue::Neutral, true),
        ItemKind::SecureNote | ItemKind::Document => (Symbol::FileText, Hue::Neutral, true),
        ItemKind::SshKey => (Symbol::Terminal, Hue::Neutral, true),
        ItemKind::Card => (Symbol::CreditCard, Hue::Green, false),
        ItemKind::Identity => (Symbol::IdCard, Hue::Blue, false),
        ItemKind::WifiNetwork => (Symbol::Wifi, Hue::Cyan, false),
    };
    let found = by_context.then(|| rule(title).or_else(|| rule(site))).flatten();
    found.unwrap_or(ItemIcon { symbol, hue })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_vectors() {
        let v: serde_json::Value = serde_json::from_str(include_str!("../../../../tests/fixtures/icons.json")).unwrap();
        let cases: Vec<[String; 4]> = serde_json::from_value(v["items"].clone()).unwrap();
        for [kind, title, site, expected] in &cases {
            let kind = serde_json::from_value(kind.as_str().into()).unwrap();
            assert_eq!(for_item(kind, title, site).symbol.name(), expected, "{kind:?} {title:?} {site:?}");
        }
    }

    #[test]
    fn no_word_is_in_two_rules() {
        let mut all: Vec<&str> = RULES.iter().flat_map(|r| r.2.split(' ')).collect();
        let total = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), total);
    }
}
