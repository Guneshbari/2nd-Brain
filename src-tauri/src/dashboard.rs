use crate::nav_guard;
use crate::notefile::validate_rel_path;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

pub const DASHBOARD_STATE_MAX_BYTES: usize = 64 * 1024;
pub const MAIN_WEBVIEW_ONLY_ERROR: &str = "Only the main webview can control dashboards";

/// Enforces the exact caller restriction recovered from `desktop` `.rodata` (`0x1bb0ede`).
pub fn ensure_main_webview(window_label: &str) -> Result<(), String> {
    if window_label == "main" {
        Ok(())
    } else {
        Err(MAIN_WEBVIEW_ONLY_ERROR.to_string())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DashboardBounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone)]
pub struct MountedView {
    pub lease: String,
    pub path: String,
    pub epoch: u64,
}

#[derive(Debug, Clone)]
pub struct MountedLink {
    pub label: String,
    pub url: String,
    pub bounds: DashboardBounds,
    pub visible: bool,
}

#[derive(Debug, Default)]
pub struct DashboardState {
    inner: Mutex<DashboardInner>,
}

#[derive(Debug, Default)]
struct DashboardInner {
    views: HashMap<String, MountedView>,
    links: HashMap<String, MountedLink>,
    widget_state: HashMap<String, String>,
}

impl DashboardState {
    pub fn mount_view(
        &self,
        vault_root: &Path,
        rel_path: &str,
        epoch: u64,
    ) -> Result<String, String> {
        let abs = validate_rel_path(vault_root, rel_path)?;
        if !abs.is_file() {
            return Err("Invalid dashboard viewer".to_string());
        }
        let lease = format!("view-{}", uuid::Uuid::new_v4());
        let mut guard = self.inner.lock().map_err(|e| e.to_string())?;
        guard.views.insert(
            lease.clone(),
            MountedView {
                lease: lease.clone(),
                path: rel_path.to_string(),
                epoch,
            },
        );
        Ok(lease)
    }

    pub fn unmount_view(&self, lease: &str, epoch: u64) -> Result<(), String> {
        let mut guard = self.inner.lock().map_err(|e| e.to_string())?;
        if let Some(existing) = guard.views.get(lease) {
            if existing.epoch == epoch {
                guard.views.remove(lease);
            }
        }
        Ok(())
    }

    pub fn mount_link(&self, url: &str, bounds: DashboardBounds) -> Result<String, String> {
        let validated = nav_guard::validate_dashboard_url(url)?;
        let label = format!("dash-link-{}", uuid::Uuid::new_v4());
        let mut guard = self.inner.lock().map_err(|e| e.to_string())?;
        guard.links.insert(
            label.clone(),
            MountedLink {
                label: label.clone(),
                url: validated,
                bounds,
                visible: true,
            },
        );
        Ok(label)
    }

    pub fn update_link(
        &self,
        label: &str,
        bounds: DashboardBounds,
        visible: bool,
    ) -> Result<(), String> {
        let mut guard = self.inner.lock().map_err(|e| e.to_string())?;
        let link = guard
            .links
            .get_mut(label)
            .ok_or_else(|| "Invalid dashboard viewer".to_string())?;
        link.bounds = bounds;
        link.visible = visible;
        Ok(())
    }

    pub fn unmount_link(&self, label: &str) -> Result<(), String> {
        let mut guard = self.inner.lock().map_err(|e| e.to_string())?;
        guard.links.remove(label);
        Ok(())
    }

    pub fn set_widget_state(&self, lease: &str, json_state: &str) -> Result<(), String> {
        if json_state.len() > DASHBOARD_STATE_MAX_BYTES {
            return Err("Dashboard state exceeds 64 KB".to_string());
        }
        let mut guard = self.inner.lock().map_err(|e| e.to_string())?;
        if !guard.views.contains_key(lease) {
            return Err("Invalid dashboard viewer".to_string());
        }
        guard
            .widget_state
            .insert(lease.to_string(), json_state.to_string());
        Ok(())
    }

    pub fn get_widget_state(&self, lease: &str) -> Result<Option<String>, String> {
        let guard = self.inner.lock().map_err(|e| e.to_string())?;
        Ok(guard.widget_state.get(lease).cloned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn mounts_unmounts_views_and_enforces_64kb_state_limit() {
        let tmp = TempDir::new().unwrap();
        let dash = tmp.path().join("home.html");
        std::fs::write(&dash, "<h1>Hello</h1>").unwrap();
        let state = DashboardState::default();

        let lease = state.mount_view(tmp.path(), "home.html", 1).unwrap();
        state
            .set_widget_state(&lease, r#"{"tab":"overview"}"#)
            .unwrap();
        assert_eq!(
            state.get_widget_state(&lease).unwrap().as_deref(),
            Some(r#"{"tab":"overview"}"#)
        );

        let oversized = "x".repeat(DASHBOARD_STATE_MAX_BYTES + 1);
        assert!(state.set_widget_state(&lease, &oversized).is_err());

        // Traversal rejected.
        assert!(state.mount_view(tmp.path(), "../secret.html", 1).is_err());

        state.unmount_view(&lease, 1).unwrap();
        assert!(state.set_widget_state(&lease, "{}").is_err());
    }

    #[test]
    fn validates_and_tracks_remote_dashboard_links() {
        let state = DashboardState::default();
        let bounds = DashboardBounds {
            x: 0.0,
            y: 0.0,
            width: 800.0,
            height: 600.0,
        };
        assert!(state
            .mount_link("https://evil.example.com", bounds.clone())
            .is_err());

        let label = state
            .mount_link("https://claude.ai/artifacts/demo", bounds.clone())
            .unwrap();
        state.update_link(&label, bounds, false).unwrap();
        state.unmount_link(&label).unwrap();
        assert!(state
            .update_link(
                &label,
                DashboardBounds {
                    x: 1.0,
                    y: 1.0,
                    width: 100.0,
                    height: 100.0
                },
                true
            )
            .is_err());
    }

    #[test]
    fn enforces_main_webview_caller_guard() {
        assert!(ensure_main_webview("main").is_ok());
        assert_eq!(
            ensure_main_webview("dashboard-child").unwrap_err(),
            MAIN_WEBVIEW_ONLY_ERROR
        );
    }
}
