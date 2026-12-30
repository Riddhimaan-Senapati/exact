//! Native host sidebar layout sync for `aside toolbarPlacement="sidebar"`.
use super::*;

#[cfg(feature = "custom-sidebar")]
pub(super) struct State {
    pub(super) host: crate::paint::SidebarHost,
    /// Last applied `(node, generation, width, height)` passed to `engine.update_owner`.
    pub(super) owner: Option<(u32, u32, u32, u32)>,
}

#[cfg(feature = "custom-sidebar")]
impl<
        C: Calls,
        H: Http,
        const DATA: bool,
        const EDITS: bool,
        const ROUTES: bool,
        const SELECT: u32,
    > Host<C, H, DATA, EDITS, ROUTES, SELECT>
{
    /// Configure the native host sidebar (GTK 4 `Paned` or Win32 Mica pane) for
    /// `aside toolbarPlacement="sidebar"`.
    pub fn set_custom_sidebar(
        &mut self,
        sidebar: Option<crate::paint::SidebarHost>,
    ) -> Result<(), String> {
        if self.sidebar.as_ref().map(|s| s.host) == sidebar {
            return Ok(());
        }
        match sidebar {
            Some(host) => match self.sidebar.as_deref_mut() {
                Some(state) => state.host = host,
                None => self.sidebar = Some(Box::new(State { host, owner: None })),
            },
            None => {
                if let Some(mut state) = self.sidebar.take() {
                    if let Some((old_node, old_gen, _, _)) = state.owner.take() {
                        let owner = exact_engine_api::ContentOwnerId {
                            node: old_node,
                            generation: old_gen,
                        };
                        let _ = self.engine.update_owner(owner, None);
                    }
                }
            }
        }
        let size = self.size;
        self.set_viewport(size, 1.);
        if self.presented.is_none() {
            if let Some(revision) = self.unshown.take() {
                self.engine.acknowledge(self.acknowledgement(revision));
            }
        }
        self.settle()
    }

    /// Whether the currently applied revision has a visible projected `aside toolbarPlacement="sidebar"`.
    pub fn has_custom_sidebar(&self) -> bool {
        self.companion.custom_sidebar.is_some()
    }

    pub(super) fn sidebar_host(&self) -> Option<crate::paint::SidebarHost> {
        self.sidebar.as_ref().map(|s| s.host)
    }

    pub(super) fn engine_viewport_size(&self, size: (u32, u32)) -> (u32, u32) {
        match self.sidebar_host() {
            Some(sb) if !sb.separated && sb.width > 0 && self.has_custom_sidebar() => {
                (size.0.saturating_sub(sb.width).max(1), size.1)
            }
            _ => size,
        }
    }

    pub(crate) fn sync_custom_sidebar(&mut self) -> bool {
        let Some(sb) = self.sidebar_host() else {
            return false;
        };
        let prev_owner = self.sidebar.as_ref().and_then(|s| s.owner);
        let was_mounted = prev_owner.is_some();
        let found = self.companion.custom_sidebar.and_then(|node| {
            let gen = self.snapshot.item(node)?.node.generation;
            Some((node, gen))
        });
        let Some((node, generation)) = found else {
            let changed = if let Some((old_node, old_gen, _, _)) =
                self.sidebar.as_deref_mut().and_then(|s| s.owner.take())
            {
                let owner = exact_engine_api::ContentOwnerId {
                    node: old_node,
                    generation: old_gen,
                };
                let _ = self.engine.update_owner(owner, None);
                true
            } else {
                false
            };
            if changed && !sb.separated {
                self.engine.resize(Viewport {
                    font: font::SIZE,
                    ..viewport(self.size)
                });
                self.stale = true;
            }
            return changed;
        };
        let w = sb.width.max(1);
        let h = if sb.height > 0 {
            sb.height
        } else {
            self.size.1
        }
        .max(1);
        let next_key = (node, generation, w, h);
        if prev_owner == Some(next_key) {
            return false;
        }
        // Withdraw the previous owner if the engine switched to a different `aside` candidate.
        if let Some((old_node, old_gen, _, _)) = prev_owner {
            if (old_node, old_gen) != (node, generation) {
                let old_owner = exact_engine_api::ContentOwnerId {
                    node: old_node,
                    generation: old_gen,
                };
                let _ = self.engine.update_owner(old_owner, None);
            }
        }
        if !was_mounted && !sb.separated {
            let engine_size = self.engine_viewport_size(self.size);
            self.engine.resize(Viewport {
                font: font::SIZE,
                ..viewport(engine_size)
            });
            self.stale = true;
        }
        let sample = exact_engine_api::OwnerSample {
            width: w as f32,
            height: h as f32,
            safe_area: exact_engine_api::SafeAreaInsets {
                top: 0.0,
                right: 0.0,
                bottom: 0.0,
                left: 0.0,
            },
            cover: 0,
        };
        let owner = exact_engine_api::ContentOwnerId { node, generation };
        let verdict = self.engine.update_owner(owner, Some(sample));
        if matches!(verdict, Verdict::Accepted | Verdict::Idle) {
            if let Some(state) = self.sidebar.as_deref_mut() {
                state.owner = Some(next_key);
            }
        }
        verdict == Verdict::Accepted || !was_mounted
    }

    pub(super) fn resize_viewport(&mut self, size: (u32, u32), text_scale: f32) {
        self.size = size;
        let engine_size = self.engine_viewport_size(size);
        self.engine.resize(Viewport {
            font: font::SIZE * text_scale,
            ..viewport(engine_size)
        });
        if self.sidebar.is_some() {
            self.sync_custom_sidebar();
        }
        self.stale = true;
    }

    pub(super) fn finish_sidebar_revision(&mut self, revision: u64, sync: bool) {
        if sync && self.sidebar.is_some() && self.sync_custom_sidebar() {
            self.engine.acknowledge(self.acknowledgement(revision));
            self.posted = true;
        } else {
            self.unshown = Some(revision);
        }
    }
}

#[cfg(not(feature = "custom-sidebar"))]
impl<
        C: Calls,
        H: Http,
        const DATA: bool,
        const EDITS: bool,
        const ROUTES: bool,
        const SELECT: u32,
    > Host<C, H, DATA, EDITS, ROUTES, SELECT>
{
    pub(super) fn resize_viewport(&mut self, size: (u32, u32), text_scale: f32) {
        self.size = size;
        self.engine.resize(Viewport {
            font: font::SIZE * text_scale,
            ..viewport(size)
        });
        self.stale = true;
    }

    pub(super) fn finish_sidebar_revision(&mut self, revision: u64, _sync: bool) {
        self.unshown = Some(revision);
    }
}
