//! O estado partilhado pelas janelas de um processo: liga o [`Store`] ao daemon.

use std::sync::Arc;

use gpui_kit::{App, AppContext, Context, Entity};
use omapasswd_next_platform::Transport;

use crate::ipc::Client;
use crate::store::{Call, Store};

pub struct AppState {
    pub store: Store,
    client: Client,
}

impl AppState {
    pub fn start(transport: Arc<dyn Transport>, cx: &mut App) -> Entity<Self> {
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
            Self { store: Store::default(), client }
        })
    }

    /// Muda o estado e faz as chamadas que a mudança pede.
    pub fn act(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Store) -> Vec<Call>) {
        let calls = change(&mut self.store);
        self.send(calls, cx);
        cx.notify();
    }

    fn send(&mut self, calls: Vec<Call>, cx: &mut Context<Self>) {
        for call in calls {
            let ticket = call.ticket();
            let reply = self.client.call(call.method, call.params);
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
