use std::path::Path;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::AppResult;
use crate::fsutil;
use crate::models::{Folder, KeyInfo, Server};

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Store {
    #[serde(default)]
    pub servers: Vec<Server>,
    #[serde(default)]
    pub keys: Vec<KeyInfo>,
    #[serde(default)]
    pub folders: Vec<Folder>,
}

impl Store {
    pub fn load(path: &Path) -> AppResult<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let bytes = std::fs::read(path)?;
        if bytes.is_empty() {
            return Ok(Self::default());
        }
        Ok(serde_json::from_slice(&bytes)?)
    }

    pub fn save(&self, path: &Path) -> AppResult<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let bytes = serde_json::to_vec_pretty(self)?;
        fsutil::write_atomic_private(path, &bytes)
    }

    /// Points all key files at `dir`, keeping their names. iOS moves the app's
    /// container on updates, so absolute paths saved earlier go stale there.
    pub fn rebase_key_paths(&mut self, dir: &Path) {
        for k in &mut self.keys {
            for p in [&mut k.private_path, &mut k.public_path] {
                if let Some(name) = Path::new(p.as_str()).file_name() {
                    *p = dir.join(name).to_string_lossy().to_string();
                }
            }
        }
    }

    pub fn find_server(&self, id: Uuid) -> Option<&Server> {
        self.servers.iter().find(|s| s.id == id)
    }

    pub fn find_server_mut(&mut self, id: Uuid) -> Option<&mut Server> {
        self.servers.iter_mut().find(|s| s.id == id)
    }

    pub fn find_folder(&self, id: Uuid) -> Option<&Folder> {
        self.folders.iter().find(|f| f.id == id)
    }

    /// Server, deren Ordner nicht (mehr) existiert, landen wieder in "Ohne Ordner".
    pub fn clear_dangling_folder_refs(&mut self) {
        let ids: Vec<Uuid> = self.folders.iter().map(|f| f.id).collect();
        for s in &mut self.servers {
            if matches!(s.folder_id, Some(id) if !ids.contains(&id)) {
                s.folder_id = None;
            }
        }
    }

    /// Servers whose jump host was deleted connect directly again.
    pub fn clear_dangling_jump_refs(&mut self) {
        let ids: Vec<Uuid> = self.servers.iter().map(|s| s.id).collect();
        for s in &mut self.servers {
            if matches!(s.jump_server_id, Some(id) if !ids.contains(&id)) {
                s.jump_server_id = None;
            }
        }
    }

    /// Servers that use `id` as jump host.
    pub fn servers_jumping_via(&self, id: Uuid) -> Vec<&Server> {
        self.servers
            .iter()
            .filter(|s| s.jump_server_id == Some(id))
            .collect()
    }

    pub fn find_key(&self, id: Uuid) -> Option<&KeyInfo> {
        self.keys.iter().find(|k| k.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rebase_moves_key_files_to_new_container() {
        let mut store: Store = serde_json::from_value(serde_json::json!({
            "keys": [{
                "id": Uuid::new_v4(),
                "name": "k",
                "algorithm": "ed25519",
                "public_openssh": "",
                "private_path": "/old/ssh/terminalox_k",
                "public_path": "/old/ssh/terminalox_k.pub",
                "created_at": "2026-01-01T00:00:00Z"
            }]
        }))
        .unwrap();
        store.rebase_key_paths(Path::new("/new/ssh"));
        let expected = |n: &str| Path::new("/new/ssh").join(n).to_string_lossy().to_string();
        assert_eq!(store.keys[0].private_path, expected("terminalox_k"));
        assert_eq!(store.keys[0].public_path, expected("terminalox_k.pub"));
    }
}
