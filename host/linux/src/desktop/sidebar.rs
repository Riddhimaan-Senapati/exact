//! Native GTK 4 split sidebar (`gtk4::Paned` + `.navigation-sidebar`) for
//! `aside toolbarPlacement="sidebar"`.
use super::*;
use crate::paint::SidebarHost;

pub(super) const DEFAULT_WIDTH: i32 = 220;
pub(super) const MIN_WIDTH: i32 = 160;
pub(super) const MAX_WIDTH: i32 = 320;

pub(super) struct SidebarPane {
    pub paned: gtk4::Paned,
    pub ground: Ground,
    pub fixed: Fixed,
}

impl SidebarPane {
    pub(super) fn new(
        main_scroll: &gtk4::ScrolledWindow,
        toggle: Option<gtk4::ToggleButton>,
        input: Sender<Action>,
    ) -> Self {
        let ground: Ground = glib::Object::new();
        ground.set_size_request(MIN_WIDTH, 1);
        let fixed = Fixed::new();
        let overlay = gtk4::Overlay::new();
        overlay.set_child(Some(&ground));
        overlay.add_overlay(&fixed);

        let scroll = gtk4::ScrolledWindow::builder()
            .child(&overlay)
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .vscrollbar_policy(gtk4::PolicyType::Automatic)
            .width_request(MIN_WIDTH)
            .build();
        scroll.add_css_class("sidebar");
        scroll.add_css_class("navigation-sidebar");

        let paned = gtk4::Paned::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .start_child(&scroll)
            .end_child(main_scroll)
            .resize_start_child(false)
            .shrink_start_child(false)
            .resize_end_child(true)
            .shrink_end_child(true)
            .position(DEFAULT_WIDTH)
            .build();

        let last_width = Rc::new(Cell::new(DEFAULT_WIDTH));
        let clamp_width = last_width.clone();
        paned.connect_position_notify(move |p| {
            if !p.start_child().is_some_and(|c| c.is_visible()) {
                return;
            }
            let pos = p.position();
            let clamped = pos.clamp(MIN_WIDTH, MAX_WIDTH);
            if pos != clamped {
                p.set_position(clamped);
            }
            clamp_width.set(clamped);
        });

        let open = Rc::new(Cell::new(true));
        let watch_open = open.clone();
        let tx = input.clone();
        scroll::watch_size(&scroll, move |w, h| {
            if watch_open.get() && w > 0 && h > 0 {
                let _ = tx.send(Action::Sidebar(SidebarHost {
                    width: w as u32,
                    height: h as u32,
                    top_inset: 0.0,
                    separated: true,
                }));
            }
        });

        if let Some(button) = &toggle {
            let scroll_ref = scroll.clone();
            let paned_ref = paned.clone();
            let saved = last_width.clone();
            let is_open = open.clone();
            let tx = input;
            button.connect_toggled(move |btn| {
                let active = btn.is_active();
                is_open.set(active);
                btn.set_tooltip_text(Some(if active {
                    "Hide Sidebar"
                } else {
                    "Show Sidebar"
                }));
                if active {
                    scroll_ref.set_visible(true);
                    let w = saved.get().clamp(MIN_WIDTH, MAX_WIDTH);
                    paned_ref.set_position(w);
                    let h = scroll_ref.height().max(1);
                    let _ = tx.send(Action::Sidebar(SidebarHost {
                        width: w as u32,
                        height: h as u32,
                        top_inset: 0.0,
                        separated: true,
                    }));
                } else {
                    let pos = paned_ref.position();
                    if (MIN_WIDTH..=MAX_WIDTH).contains(&pos) {
                        saved.set(pos);
                    }
                    scroll_ref.set_visible(false);
                    let _ = tx.send(Action::Sidebar(SidebarHost {
                        width: 0,
                        height: 0,
                        top_inset: 0.0,
                        separated: true,
                    }));
                }
            });
        }

        Self {
            paned,
            ground,
            fixed,
        }
    }
}
