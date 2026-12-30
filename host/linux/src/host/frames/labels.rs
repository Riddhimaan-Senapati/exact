//! Pango text over a frame that may be clear beneath it.
use crate::font::{ParagraphFacts, SIZE};
use crate::frame::{Frame, Grid, Rect};
use crate::paint::{Label, Native, Quad, Run, View};
use crate::shaped::{ellipsize, fit, from_meta, language, Caption, Measurer};
use exact_core_engine::TerminalNodeMeta;
use exact_scene::{Text, TextStyle};
use pangocairo::{cairo, pango, pango::prelude::FontMapExt};
use std::collections::HashMap;

#[derive(PartialEq)]
struct Shape {
    fonts: (u32, u32),
    run: crate::shaped::Run,
    width: u32,
    height: i32,
    alignment: u32,
    whitespace: u8,
    overflow: u8,
}

struct Saved {
    text: Box<str>,
    shape: Shape,
    caption: Caption,
}

/// The labels of one session, in the font context that measured them.
pub(super) struct Labels {
    measure: Measurer,
    pub grid: Grid,
    /// Why a label could not be drawn.
    pub failure: Option<String>,
    saved: [Option<Box<Saved>>; 128],
    stamp: (u64, u32, u32, u32),
    bounds: HashMap<u32, (u32, i32, Rect)>,
}

/// The one text among a button's children, which has the button's font.
fn title(view: &View<'_>, button: u32) -> Option<u32> {
    let children = &view.snapshot.item(button)?.children;
    let mut texts = (children.iter()).filter(|&&id| view.snapshot.row::<Text>(id).is_some());
    texts.next().filter(|_| texts.next().is_none()).copied()
}

impl Labels {
    pub fn new(measure: Measurer, grid: Grid) -> Result<Self, String> {
        // The desktop's subpixel order would colour the edges of a glyph over a clear ground.
        let mut options = cairo::FontOptions::new().map_err(|why| why.to_string())?;
        options.set_antialias(cairo::Antialias::Gray);
        pangocairo::functions::context_set_font_options(&measure.context, Some(&options));
        Ok(Self {
            measure,
            grid,
            failure: None,
            saved: std::array::from_fn(|_| None),
            stamp: Default::default(),
            bounds: HashMap::new(),
        })
    }

    fn layout(&self, view: &View<'_>, face: u32, text: &str, runs: &[Run]) -> pango::Layout {
        let plain = TerminalNodeMeta::plain();
        let meta = |id| view.companion.node(id).unwrap_or(&plain);
        let run = |id, end, ink| {
            let mut run = from_meta(meta(id), end, ink, language(view.snapshot, id));
            if run.face.size <= 0. {
                run.face.size = SIZE;
            }
            run
        };
        let attrs = pango::AttrList::new();
        if runs.is_empty() {
            run(face, u32::MAX, None).apply(&attrs, 0);
        }
        for part in runs {
            let (start, end) = (part.bytes.start as u32, part.bytes.end as u32);
            let mut run = run(part.node, end, Some(part.ink));
            run.decoration = part.decoration;
            run.apply(&attrs, start);
            if let Some(inks) = &part.line_inks {
                run.colour_lines(&attrs, start, inks);
            }
            // A highlight inside another one covers it.
            if let Some(rgba) = part.backgrounds.last() {
                let [r, g, b, a] = rgba.to_be_bytes().map(|n| u16::from(n) * 257);
                let fill: pango::Attribute = pango::AttrColor::new_background(r, g, b).into();
                for mut attr in [fill, pango::AttrInt::new_background_alpha(a).into()] {
                    attr.set_start_index(start);
                    attr.set_end_index(end);
                    attrs.insert(attr);
                }
            }
        }
        let layout = pango::Layout::new(&self.measure.context);
        layout.set_text(text);
        layout.set_attributes(Some(&attrs));
        layout
    }

    fn caption(&self, view: &View<'_>, label: &Label<'_>) -> Caption {
        let face = if label.button {
            title(view, label.id).unwrap_or(label.face)
        } else {
            label.face
        };
        let layout = self.layout(view, face, label.text, label.runs);
        let room = label.rect.h;
        if label.button {
            let height = layout.pixel_size().1;
            let edges = [((room - height) / 2) as f32, 0., 0., 0.];
            let middle = (0.5, &ParagraphFacts::default());
            return Caption::lay(layout, middle, label.rect.w as f32, edges, height, 0.);
        }
        let width = label.width as f32;
        let (align, face) = fit_text(&layout, view, label.id, width);
        Caption::lay(layout, (align, &face), width, [0.; 4], room, 0.)
    }

    // A short plain label can move or change colour while its lines still fit.
    fn shape(&self, view: &View<'_>, label: &Label<'_>) -> Shape {
        let plain = TerminalNodeMeta::plain();
        let meta = view.companion.node(label.id).unwrap_or(&plain);
        Shape {
            fonts: (self.stamp.2, self.stamp.3),
            run: from_meta(meta, u32::MAX, None, language(view.snapshot, label.id)),
            width: label.width,
            height: label.rect.h,
            alignment: view
                .snapshot
                .row::<TextStyle>(label.id)
                .map_or(0, |(row, _)| row.alignment),
            whitespace: meta.white_space,
            overflow: meta.text_overflow,
        }
    }

    fn draw(
        &mut self,
        view: &View<'_>,
        frame: &mut Frame,
        label: &Label<'_>,
    ) -> Result<(), cairo::Error> {
        // Glyphs may reach outside the label's box, but never outside its clip.
        let clip = self.grid.clip(label.clip);
        let visible = clip.rect.intersect(frame.bounds());
        if visible.is_empty() || label.ink & 255 == 0 && label.runs.is_empty() {
            return Ok(());
        }
        let area = |ink: Rect| {
            // Antialiasing can reach one pixel beyond the ink.
            let around = Rect::new(
                label.rect.x + ink.x - 1,
                label.rect.y + ink.y - 1,
                ink.w + 2,
                ink.h + 2,
            );
            self.grid.rect(around).intersect(visible)
        };
        // A scroll can move a label without changing its scene. The bounds
        // table alone can tell us that a row is still outside the clip.
        let plain = !label.button
            && label.runs.is_empty()
            && label.id == label.face
            && view
                .snapshot
                .row::<Text>(label.id)
                .is_some_and(|(_, text)| text == label.text);
        if plain {
            let scene = &view.snapshot.header;
            let context = &self.measure.context;
            let stamp = (
                scene.revision,
                scene.generation,
                context.serial(),
                context.font_map().map_or(0, |map| map.serial()),
            );
            if stamp != self.stamp {
                self.stamp = stamp;
                self.bounds.clear();
            }
            if let Some(&(width, height, ink)) = self.bounds.get(&label.id) {
                if width == label.width && height == label.rect.h && area(ink).is_empty() {
                    return Ok(());
                }
            }
        }
        // A node selects a slot. Reuse across revisions also needs the same
        // text, typography, space and font context.
        let slot = label.id as usize % self.saved.len();
        let shape = (plain && label.text.len() <= 128).then(|| self.shape(view, label));
        let mut fresh = None;
        let caption = match self.saved[slot].as_deref() {
            Some(old) if Some(&old.shape) == shape.as_ref() && old.text.as_ref() == label.text => {
                &old.caption
            }
            _ => fresh.insert(self.caption(view, label)),
        };
        let mut ink = caption.ink;
        if label.runs.iter().any(|run| !run.backgrounds.is_empty()) {
            let (width, height) = caption.layout.pixel_size();
            let line = Rect::new(
                caption.origin.0,
                caption.origin.1,
                label.rect.w.max(width),
                height,
            );
            ink = ink.span(line);
        }
        let area = area(ink);
        if area.is_empty() {
            if plain {
                self.bounds
                    .insert(label.id, (label.width, label.rect.h, ink));
            }
            return Ok(());
        }
        let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, area.w, area.h)?;
        {
            let ctx = cairo::Context::new(&surface)?;
            let (sx, sy) = self.grid.scale();
            let (left, top) = self.grid.origin();
            ctx.translate(-f64::from(left + area.x), -f64::from(top + area.y));
            ctx.scale(sx.into(), sy.into());
            let [r, g, b, a] = label.ink.to_be_bytes().map(|n| f64::from(n) / 255.);
            ctx.set_source_rgba(r, g, b, a);
            caption.draw(&ctx, label.rect.x, label.rect.y);
            ctx.status()?;
        }
        surface.flush();
        let data = surface.data().map_err(|_| cairo::Error::SurfaceFinished)?;
        // An ARGB32 row has no padding, and its words are the frame's.
        frame.over(area, bytemuck::cast_slice(&data), clip);
        // Offscreen rows must not evict the lines still on display.
        if let (Some(shape), Some(caption)) = (shape, fresh) {
            self.saved[slot] = Some(Box::new(Saved {
                text: label.text.into(),
                shape,
                caption,
            }));
        }
        Ok(())
    }
}

fn fit_text(layout: &pango::Layout, view: &View<'_>, id: u32, width: f32) -> (f32, ParagraphFacts) {
    let plain = TerminalNodeMeta::plain();
    let paragraph = view.companion.node(id).unwrap_or(&plain);
    let face = paragraph.paragraph.unwrap_or_default();
    let style = view.snapshot.row::<TextStyle>(id);
    let alignment = style.map_or(0, |(row, _)| row.alignment);
    let cut = ellipsize(paragraph, face.clamp);
    let align = fit(layout, paragraph, (&face, cut), alignment, width);
    (align, face)
}

impl Native for Labels {
    fn grid(&self) -> Grid {
        self.grid
    }

    fn set_grid(&mut self, grid: Grid) {
        self.grid = grid;
    }

    fn title_height(&mut self, view: &View<'_>, id: u32, text: &str, width: f32) -> f32 {
        let layout = self.layout(view, id, text, &[]);
        fit_text(&layout, view, id, width);
        layout.pixel_size().1 as f32
    }

    fn label(
        &mut self,
        view: &View<'_>,
        frame: &mut Frame,
        label: Label<'_>,
        _batch: &mut Option<&mut Vec<Quad>>,
    ) -> bool {
        if let Err(why) = self.draw(view, frame, &label) {
            self.failure = Some(format!("could not draw {:?}: {why}", label.text));
        }
        true
    }

    fn shapes(&self) -> bool {
        true
    }
}
