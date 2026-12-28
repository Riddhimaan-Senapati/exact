use super::*;
use crate::CoreLayoutDriver;

impl CoreLayoutDriver {
    pub(crate) fn refresh_select(&mut self, id: SlotId, key: NodeKey) {
        self.refresh_leaf(id, key);
        // A column can reuse the previous cross size when the control's height is unchanged.
        if let Some(parent) = self.job.tree().parent(key) {
            self.job.mark_dirty(parent);
        }
    }

    /// Each option can become the title without changing the pop-up's size. The line under a title
    /// shows in the menu only.
    pub(super) fn option_labels(&self, id: SlotId, kind: LayoutKind) -> Option<Rc<str>> {
        if kind != LayoutKind::Select || !self.native_button_sizing {
            return None;
        }
        let select = self.nodes.find(&crate::slot_key(id))?;
        let mut labels = String::new();
        self.collect_options(select, &mut labels);
        Some(Rc::from(labels))
    }

    fn collect_options(&self, holder: &crate::NodeMeta, labels: &mut String) {
        for child in holder.captions.iter().flat_map(|ids| ids.iter()) {
            let Some(option) = self.nodes.find(&crate::slot_key(*child)) else {
                continue;
            };
            if option.kind == LayoutKind::Container {
                self.collect_options(option, labels);
                continue;
            }
            let label = match &*option.text {
                "" => self.reservations.get(child).map_or("", |s| s.as_ref()),
                text => text.split("\t\n").next().unwrap_or_default(),
            };
            if !label.is_empty() {
                labels.push_str(label);
                labels.push('\n');
            }
        }
    }
}

impl CoreLeaf {
    pub(super) fn select_size(
        &self,
        default: [i32; 2],
        font: MeasureFont<'_>,
    ) -> Result<[i32; 2], LeafFailure> {
        if self.kind != LayoutKind::Select {
            return Ok(default);
        }
        if let Some((m, _)) = self.intrinsic.get() {
            return Ok([m.width, m.height]);
        }
        let source = self.measurer.borrow();
        let body = exact_core::layout_seam::point_units(source.popup_font.points())
            .map_err(|_| LeafFailure::InvalidReply)?;
        #[cfg(exact_host_appkit)]
        let fit = self.extras.as_ref().and_then(|e| e.control_fit);
        #[cfg(exact_host_appkit)]
        let font = if fit.is_some() {
            font
        } else {
            // An unsized AppKit menu keeps the font sampled when the window opened.
            let mut style = ComputedStyle::default();
            style.font_size = body;
            MeasureFont {
                size: font_size(LayoutKind::Select, &style),
                typography: None,
                ..font
            }
        };
        let Some((w, h)) = self.reservation_bounds(&source, font)? else {
            return Ok(default);
        };
        #[cfg(exact_host_appkit)]
        let (width, height) = match fit {
            Some([x, y]) => (w.saturating_add(x), h.max(y)),
            None => (default[0].max(w.saturating_add(48 * 64)), default[1].max(h)),
        };
        #[cfg(not(exact_host_appkit))]
        let (width, height) = (
            default[0].max(w.saturating_add(popup_insets(body, font.size.units))),
            default[1].max(h),
        );
        let m = Measurement {
            width,
            height,
            ..Measurement::default()
        };
        self.intrinsic.set(Some((m, None)));
        Ok([m.width, m.height])
    }
}

// UIKit scales the indicator with the reader's text size and the title insets
// with the difference between the title and body fonts. Below a 23 pt title
// the arrow sets the floor: 43 pt at a 47 pt body, 47 pt at 53 pt.
#[cfg(not(exact_host_appkit))]
fn popup_insets(body: i32, title: i32) -> i32 {
    let extra = (title.max(23 * 64) - body) / 3;
    (body.min(53 * 64) + 4 * 64 + extra).max(40 * 64)
}
