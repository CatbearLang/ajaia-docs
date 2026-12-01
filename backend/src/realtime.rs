use std::collections::HashMap;

use serde::Serialize;
use tokio::sync::{RwLock, broadcast};
use uuid::Uuid;

use crate::models::{PresenceUser, ShareRole};

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WsServerEvent {
    Presence {
        doc_id: String,
        users: Vec<PresenceUser>,
    },
    DocUpdated {
        doc_id: String,
        title: String,
        header_html: String,
        content_html: String,
        footer_html: String,
        version: u64,
        updated_by: String,
        updated_by_name: String,
        updated_at: String,
    },
    DocDeleted {
        doc_id: String,
    },
    CommentsUpdated {
        doc_id: String,
        actor_id: String,
        actor_name: String,
    },
    ShareUpdated {
        doc_id: String,
        target_user_id: String,
        role: ShareRole,
    },
    AccessRevoked {
        doc_id: String,
        target_user_id: String,
    },
}

struct Room {
    tx: broadcast::Sender<WsServerEvent>,
    /// Maps unique connection_id -> PresenceUser (allows multiple tabs per user cleanly)
    connections: HashMap<String, PresenceUser>,
}

impl Room {
    fn new() -> Self {
        let (tx, _) = broadcast::channel(64);
        Self {
            tx,
            connections: HashMap::new(),
        }
    }

    fn unique_users(&self) -> Vec<PresenceUser> {
        let mut seen: HashMap<String, PresenceUser> = HashMap::new();
        for u in self.connections.values() {
            seen.entry(u.id.clone()).or_insert_with(|| u.clone());
        }
        let mut users: Vec<PresenceUser> = seen.into_values().collect();
        users.sort_by(|a, b| a.name.cmp(&b.name));
        users
    }
}

/// Real-time collaboration hub managing per-document WebSocket rooms,
/// active user presence, live edits, comment updates, and access revocation.
#[derive(Default)]
pub struct RealtimeHub {
    rooms: RwLock<HashMap<String, Room>>,
}

impl RealtimeHub {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn join(
        &self,
        doc_id: &str,
        user: PresenceUser,
    ) -> (String, broadcast::Receiver<WsServerEvent>, Vec<PresenceUser>) {
        let conn_id = Uuid::new_v4().simple().to_string();
        let mut rooms = self.rooms.write().await;
        let room = rooms.entry(doc_id.to_string()).or_insert_with(Room::new);
        let rx = room.tx.subscribe();
        room.connections.insert(conn_id.clone(), user);
        let users = room.unique_users();
        let _ = room.tx.send(WsServerEvent::Presence {
            doc_id: doc_id.to_string(),
            users: users.clone(),
        });
        (conn_id, rx, users)
    }

    pub async fn leave(&self, doc_id: &str, conn_id: &str) {
        let mut rooms = self.rooms.write().await;
        let should_remove = if let Some(room) = rooms.get_mut(doc_id) {
            room.connections.remove(conn_id);
            let users = room.unique_users();
            let _ = room.tx.send(WsServerEvent::Presence {
                doc_id: doc_id.to_string(),
                users,
            });
            room.connections.is_empty()
        } else {
            false
        };
        if should_remove {
            rooms.remove(doc_id);
        }
    }

    pub async fn broadcast(&self, doc_id: &str, event: WsServerEvent) {
        let rooms = self.rooms.read().await;
        if let Some(room) = rooms.get(doc_id) {
            let _ = room.tx.send(event);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(id: &str, name: &str) -> PresenceUser {
        PresenceUser {
            id: id.into(),
            name: name.into(),
            email: format!("{id}@ajaia.dev"),
            avatar_color: "#0f766e".into(),
        }
    }

    #[tokio::test]
    async fn deduplicates_multi_tab_presence_and_cleans_up_empty_rooms() {
        let hub = RealtimeHub::new();
        let alice = user("user-alice", "Alice");
        let bob = user("user-bob", "Bob");

        let (c1, mut rx1, u1) = hub.join("doc-1", alice.clone()).await;
        assert_eq!(u1.len(), 1);

        let (c2, _rx2, u2) = hub.join("doc-1", alice.clone()).await;
        assert_eq!(u2.len(), 1, "Same user across two tabs should deduplicate");

        let (c3, _rx3, u3) = hub.join("doc-1", bob).await;
        assert_eq!(u3.len(), 2);

        hub.broadcast(
            "doc-1",
            WsServerEvent::DocDeleted {
                doc_id: "doc-1".into(),
            },
        )
        .await;

        let mut saw_deleted = false;
        while let Ok(ev) = rx1.try_recv() {
            if matches!(ev, WsServerEvent::DocDeleted { .. }) {
                saw_deleted = true;
            }
        }
        assert!(saw_deleted);

        hub.leave("doc-1", &c1).await;
        assert_eq!(
            hub.rooms.read().await.get("doc-1").unwrap().unique_users().len(),
            2
        );

        hub.leave("doc-1", &c2).await;
        hub.leave("doc-1", &c3).await;
        assert!(!hub.rooms.read().await.contains_key("doc-1"));
    }
}
