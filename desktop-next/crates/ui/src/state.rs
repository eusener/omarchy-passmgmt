//! O estado partilhado pelas janelas de um processo: liga o [`Store`] ao daemon.

use std::sync::Arc;

use gpui_kit::{App, AppContext, Context, Entity};
use omapasswd_next_platform::Transport;

use crate::ipc::Client;
use crate::store::{Call, Scope, Store};

pub struct AppState {
    pub store: Store,
    /// `None` nos testes de tela, que respondem às chamadas à mão.
    client: Option<Client>,
    #[cfg(test)]
    pub sent: Vec<Call>,
}

impl AppState {
    pub fn start(scope: Scope, transport: Arc<dyn Transport>, cx: &mut App) -> Entity<Self> {
        let (client, events) = Client::start(transport);
        cx.new(|cx| {
            cx.spawn(async move |this, cx| {
                while let Ok(event) = events.recv().await {
                    let handled = this.update(cx, |this: &mut Self, cx| this.act(cx, |store| store.on_event(event)));
                    if handled.is_err() {
                        return; // o estado foi descartado
                    }
                }
            })
            .detach();
            Self::new(scope, Some(client))
        })
    }

    pub(crate) fn new(scope: Scope, client: Option<Client>) -> Self {
        Self {
            store: Store::new(scope),
            client,
            #[cfg(test)]
            sent: Vec::new(),
        }
    }

    /// Muda o estado e faz as chamadas que a mudança pede.
    pub fn act(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Store) -> Vec<Call>) {
        let calls = change(&mut self.store);
        self.send(calls, cx);
        cx.notify();
    }

    fn send(&mut self, calls: Vec<Call>, cx: &mut Context<Self>) {
        let Some(client) = &self.client else {
            #[cfg(test)]
            self.sent.extend(calls);
            return;
        };
        for mut call in calls {
            let ticket = call.ticket();
            let reply = client.call(call.method, std::mem::take(&mut call.params.0));
            cx.spawn(async move |this, cx| {
                let reply = reply.await;
                let _ = this.update(cx, |this: &mut Self, cx| {
                    let calls = this.store.on_reply(ticket, reply);
                    this.send(calls, cx);
                    cx.notify();
                });
            })
            .detach();
        }
    }
}
