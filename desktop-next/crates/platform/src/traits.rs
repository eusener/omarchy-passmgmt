use std::io::{self, Read, Write};
use std::sync::Arc;

/// Uma conexão aberta com o daemon.
pub struct Connection {
    pub reader: Box<dyn Read + Send>,
    pub writer: Box<dyn Write + Send>,
    /// Encerra a conexão e solta quem estiver lendo.
    pub close: Box<dyn Fn() + Send + Sync>,
}

pub trait Transport: Send + Sync {
    fn connect(&self) -> io::Result<Connection>;
}

/// Onde um pedido ou o acesso rápido aparece.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    /// Desce da borda de cima da tela.
    Panel,
    /// Janela pequena, acima das outras.
    Modal,
}

pub trait Shell: Send + Sync {
    fn surface(&self) -> Surface;
    /// As animações do sistema estão ligadas?
    fn animations(&self) -> bool;
    /// Põe o serviço local para rodar, se ele está parado.
    fn start_service(&self);
    /// Abre a janela do app atual.
    fn open_current_app(&self) -> Result<(), String>;
    /// Abre o acesso rápido do app do segundo plano, no processo dele.
    fn open_quick(&self) -> Result<(), String>;
    /// Devolve o ícone da bandeja ao app do segundo plano.
    fn start_background_app(&self) -> Result<(), String>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Claim {
    /// Esta é a janela da sessão.
    Primary,
    /// Outra já estava aberta e foi mostrada.
    Forwarded,
    /// Outra tem o lugar e não responde: abre-se esta, sem ícone na bandeja.
    Unresponsive,
}

pub type Callback = Arc<dyn Fn() + Send + Sync>;

/// Uma janela principal por sessão.
pub trait Instance {
    /// `on_show` é chamado quando alguém tenta abrir o app outra vez.
    fn claim(&mut self, on_show: Callback) -> Claim;
}

/// Mantém uma observação enquanto existir.
pub type Watch = Box<dyn Send>;

pub trait Locale: Send + Sync {
    /// O idioma no formato `pt-BR` ou `en`.
    fn language(&self) -> String;
    fn watch(&self, on_change: Callback) -> Option<Watch>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemePreference {
    #[default]
    System,
    Light,
    Dark,
}

/// O modo claro ou escuro escolhido no sistema.
pub trait SystemTheme: Send + Sync {
    /// Falso também quando o sistema não informa.
    fn dark(&self) -> bool;
    fn watch(&self, on_change: Callback) -> Option<Watch>;
}

/// Preferências só deste app, partilhadas entre a janela e os painéis.
pub trait Prefs: Send + Sync {
    fn theme(&self) -> ThemePreference;
    fn set_theme(&self, theme: ThemePreference) -> io::Result<()>;
    fn watch(&self, on_change: Callback) -> Option<Watch>;
}

pub trait Autostart: Send + Sync {
    fn enabled(&self) -> bool;
    fn set_enabled(&self, on: bool) -> io::Result<()>;
}

/// Aviso do sistema, para quando não há janela.
pub trait Notifier: Send + Sync {
    fn notify(&self, title: &str, body: &str) -> Result<(), String>;
}

/// O que o ícone na bandeja mostra. Os textos já vêm traduzidos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayState {
    pub locked: bool,
    pub title: String,
    pub items: Vec<(TrayAction, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    /// Clique no ícone: mostra ou esconde a janela.
    Toggle,
    Open,
    Quick,
    Lock,
    Unlock,
    Sync,
    Quit,
}

pub trait TrayHandle: Send {
    fn update(&self, state: TrayState);
    /// O ícone está à vista? Falso enquanto o outro app ainda tem o dele, e sem
    /// uma barra que mostre ícones.
    fn active(&self) -> bool;
}

/// Descartar o `TrayHandle` tira o ícone.
pub trait Tray {
    fn show(
        &self,
        state: TrayState,
        on_action: Arc<dyn Fn(TrayAction) + Send + Sync>,
    ) -> Result<Box<dyn TrayHandle>, String>;
}
