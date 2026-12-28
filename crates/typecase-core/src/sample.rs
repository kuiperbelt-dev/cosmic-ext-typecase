//! A line of text in one font as a picture. Each picture has a font system of its own that holds this font alone: the
//! small files Google sends for a sample have the name of the whole font, and would stand in its way in the
//! toolkit's font system. A letter the font lacks shows as its empty box, not as a letter of another font.

use std::collections::BTreeSet;
use std::sync::Arc;

use cosmic_text::fontdb::{Database, Source};
use cosmic_text::{
    Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, SwashCache, Weight, Wrap,
};
use ttf_parser::{Face, GlyphId, OutlineBuilder, RgbaColor, Tag, Transform, colr};

#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    /// The font file, and the place of the font in it.
    pub font: Arc<Vec<u8>>,
    pub index: u32,
    pub weight: u16,
    pub text: String,
    /// Size and line height in real pixels.
    pub size: f32,
    pub line: f32,
    /// The text wraps at this many real pixels. `None`: one line, as wide as it gets.
    pub width: Option<f32>,
    pub color: [u8; 3],
}

#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    /// Four bytes a pixel: red, green, blue, opacity.
    pub rgba: Vec<u8>,
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Picture({} by {})", self.width, self.height)
    }
}

/// No picture is larger than this on a side, whatever the text.
const MOST: u32 = 8192;
/// Room at the left and right for letters that reach over their place, as a share of the size.
const OVERHANG: f32 = 0.25;

/// One font alone, ready to draw with.
struct One {
    fonts: FontSystem,
    cache: SwashCache,
    name: String,
    style: cosmic_text::Style,
    stretch: cosmic_text::Stretch,
    weight: Weight,
}

impl One {
    /// `None` when the font cannot be read.
    fn new(ask: &Ask) -> Option<One> {
        let mut db = Database::new();
        db.load_font_source(Source::Binary(ask.font.clone()));
        let face = db.faces().find(|f| f.index == ask.index)?;
        let (name, style, stretch) = (face.families.first()?.0.clone(), face.style, face.stretch);
        // The other fonts of a collection would take part in the choice.
        let others: Vec<_> = db
            .faces()
            .filter(|f| f.index != ask.index)
            .map(|f| f.id)
            .collect();
        others.into_iter().for_each(|id| db.remove_face(id));
        Some(One {
            fonts: FontSystem::new_with_locale_and_db("en-US".into(), db),
            cache: SwashCache::new(),
            name,
            style,
            stretch,
            weight: Weight(ask.weight),
        })
    }

    fn lay_out(&mut self, text: &str, size: f32, line: f32, width: Option<f32>) -> Buffer {
        let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(size, line));
        buffer.set_wrap(if width.is_some() {
            Wrap::WordOrGlyph
        } else {
            Wrap::None
        });
        buffer.set_size(width, None);
        let attrs = Attrs::new()
            .family(Family::Name(&self.name))
            .weight(self.weight)
            .style(self.style)
            .stretch(self.stretch);
        buffer.set_text(text, &attrs, Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.fonts, false);
        buffer
    }

    /// The rows of pixels the letters cover, counted from the top of the first line: they can reach above it and
    /// below the last one.
    fn reach(&mut self, buffer: &mut Buffer) -> (i32, i32) {
        let mut reach: Option<(i32, i32)> = None;
        let white = Color::rgb(255, 255, 255);
        buffer.draw(&mut self.fonts, &mut self.cache, white, |_, y, _, h, c| {
            if c.a() != 0 {
                let (top, bottom) = reach.unwrap_or((y, y));
                reach = Some((top.min(y), bottom.max(y + h as i32)));
            }
        });
        reach.unwrap_or_default()
    }

    /// One line of `text`, smaller if its letters are taller than the line, and how far down to draw it so that
    /// none is cut.
    fn in_one_line(&mut self, text: &str, mut size: f32, line: f32) -> (Buffer, i32) {
        let mut buffer = self.lay_out(text, size, line, None);
        let (mut top, mut bottom) = self.reach(&mut buffer);
        // Hinting can leave the smaller letters a pixel over, so they are looked at again.
        for _ in 0..3 {
            if (bottom - top) as f32 <= line {
                break;
            }
            size *= (line - 1.0) / (bottom - top) as f32;
            buffer = self.lay_out(text, size, line, None);
            (top, bottom) = self.reach(&mut buffer);
        }
        let down = if top < 0 {
            -top
        } else {
            (line as i32 - bottom).min(0)
        };
        (buffer, down)
    }

    /// Draws `buffer` with its top left corner at `left` and `down`.
    fn ink(&mut self, buffer: &mut Buffer, picture: &mut Picture, at: (i32, i32), color: [u8; 3]) {
        let (left, down) = at;
        let [r, g, b] = color;
        let (width, height) = (picture.width as i32, picture.height as i32);
        buffer.draw(
            &mut self.fonts,
            &mut self.cache,
            Color::rgb(r, g, b),
            |x, y, w, h, c| {
                if c.a() == 0 {
                    return;
                }
                for (px, py) in (0..h as i32)
                    .flat_map(|j| (0..w as i32).map(move |i| (x + i + left, y + j + down)))
                {
                    if (0..width).contains(&px) && (0..height).contains(&py) {
                        let at = (py as usize * width as usize + px as usize) * 4;
                        // Letters may touch: the stronger one stays.
                        if c.a() >= picture.rgba[at + 3] {
                            picture.rgba[at..at + 4].copy_from_slice(&[c.r(), c.g(), c.b(), c.a()]);
                        }
                    }
                }
            },
        );
    }
}

fn empty(width: f32, height: f32) -> Picture {
    let side = |s: f32| (s.ceil() as u32).clamp(1, MOST);
    let (width, height) = (side(width), side(height));
    Picture {
        width,
        height,
        rgba: vec![0; width as usize * height as usize * 4],
    }
}

fn wide(buffer: &Buffer) -> (f32, usize) {
    buffer
        .layout_runs()
        .fold((0.0, 0), |(w, n), run| (run.line_w.max(w), n + 1))
}

/// `None` when the font cannot be read, or its letters are far larger than they should be.
pub fn draw(ask: &Ask) -> Option<Picture> {
    let mut one = One::new(ask)?;
    let edge = (ask.size * OVERHANG).ceil();
    let width = ask.width.map(|w| (w - 2.0 * edge).max(ask.size));
    let mut buffer = one.lay_out(&ask.text, ask.size, ask.line, width);
    if ink_needed(ask, &buffer) > INK_MOST {
        return None;
    }
    // A single line keeps its height. Wrapped text grows by what reaches over it, by a line at most on each side.
    let (down, more) = if width.is_none() {
        let down;
        (buffer, down) = one.in_one_line(&ask.text, ask.size, ask.line);
        (down, 0.0)
    } else {
        let (top, bottom) = one.reach(&mut buffer);
        let tall = wide(&buffer).1 as f32 * ask.line;
        let above = (-top as f32).clamp(0.0, ask.line);
        let below = (bottom as f32 - tall).clamp(0.0, ask.line);
        (above as i32, above + below)
    };
    let (w, lines) = wide(&buffer);
    let mut picture = empty(w + 2.0 * edge, lines as f32 * ask.line + more);
    one.ink(&mut buffer, &mut picture, (edge as i32, down), ask.color);
    Some(without_margin(picture, edge as u32))
}

/// Cuts up to `most` empty columns at the left, so that the letters of every font start at the same place.
fn without_margin(p: Picture, most: u32) -> Picture {
    let row = p.width as usize * 4;
    let empty = |x: u32| p.rgba.chunks_exact(row).all(|r| r[x as usize * 4 + 3] == 0);
    let cut = (0..most.min(p.width - 1)).take_while(|x| empty(*x)).count();
    Picture {
        width: p.width - cut as u32,
        height: p.height,
        rgba: p
            .rgba
            .chunks_exact(row)
            .flat_map(|r| &r[cut * 4..])
            .copied()
            .collect(),
    }
}

/// The characters of `ask.text` side by side, each in the middle of a cell `ask.line` wide and high.
pub fn draw_cells(ask: &Ask) -> Option<Picture> {
    let mut one = One::new(ask)?;
    let cell = ask.line.round();
    let mut picture = empty(cell * ask.text.chars().count() as f32, cell);
    let mut left_to_ink = INK_MOST;
    for (i, c) in ask.text.chars().enumerate() {
        let mut text = [0; 4];
        let text = c.encode_utf8(&mut text);
        left_to_ink -= ink_needed(ask, &one.lay_out(text, ask.size, cell, None));
        if left_to_ink < 0.0 {
            return None;
        }
        let (mut buffer, down) = one.in_one_line(text, ask.size, cell);
        let left = cell * i as f32 + (cell - wide(&buffer).0) / 2.0;
        one.ink(&mut buffer, &mut picture, (left as i32, down), ask.color);
    }
    Some(picture)
}

/// The text to show a font with: `wanted` if the font has its letters, else some of its own characters.
pub fn text_for(bytes: &[u8], index: u32, wanted: &str) -> String {
    let Ok(face) = Face::parse(bytes, index) else {
        return wanted.to_string();
    };
    let letters: Vec<char> = wanted.chars().filter(|c| !c.is_whitespace()).collect();
    let has = letters
        .iter()
        .filter(|c| face.glyph_index(**c).is_some())
        .count();
    if has * 2 >= letters.len() {
        return wanted.to_string();
    }
    let own = characters(&face, 4000);
    // Letters from the middle of what it has: the start is often marks and numbers.
    let good: Vec<char> = own.iter().copied().filter(|c| c.is_alphabetic()).collect();
    let good = if good.is_empty() { own } else { good };
    let step = (good.len() / 14).max(1);
    let picked: String = good.iter().step_by(step).take(14).collect();
    if picked.is_empty() {
        wanted.to_string()
    } else {
        picked
    }
}

/// Marks that steer the text and show nothing, and places each font fills as it likes.
fn is_invisible(c: char) -> bool {
    matches!(
        c as u32,
        0xAD | 0x34F
            | 0x61C
            | 0x180B..=0x180F
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x206F
            | 0xE000..=0xF8FF
            | 0xFE00..=0xFE0F
            | 0xFEFF
            | 0xE0000..
    )
}

/// Every character of a font file's font.
pub fn characters_in(bytes: &[u8], index: u32) -> Vec<char> {
    Face::parse(bytes, index)
        .map(|f| characters(&f, usize::MAX))
        .unwrap_or_default()
}

/// Past this there are only private and invisible characters.
const LAST: u32 = 0x3FFFF;
/// The most tables of a font that are asked for a character. Real fonts have two or three.
const TABLES: usize = 8;

/// Up to `most` characters the font has, in order, without spaces and controls. Each character is asked for once: the
/// ranges a font lists can overlap and be endless.
pub fn characters(face: &Face, most: usize) -> Vec<char> {
    let tables: Vec<_> = face
        .tables()
        .cmap
        .iter()
        .flat_map(|c| c.subtables)
        .filter(|t| t.is_unicode())
        .take(TABLES)
        .collect();
    (0x21..=LAST)
        .filter(|c| {
            tables
                .iter()
                .any(|t| t.glyph_index(*c).is_some_and(|g| g.0 != 0))
        })
        .filter_map(char::from_u32)
        .filter(|c| !c.is_whitespace() && !c.is_control() && !is_invisible(*c))
        .take(most)
        .collect()
}

/// The file can be read as a font.
pub fn is_font(bytes: &[u8]) -> bool {
    Face::parse(bytes, 0).is_ok()
}

/// The most pixels the letters of one picture may take. They are drawn whole before they are cut to the picture, and
/// a font can make each as large as it likes.
const INK_MOST: f32 = 32_000_000.0;

/// The box around an outline, in the font's units.
#[derive(Default)]
struct Extent(Option<[f32; 4]>);

impl Extent {
    fn at(&mut self, x: f32, y: f32) {
        let [l, b, r, t] = self.0.unwrap_or([x, y, x, y]);
        self.0 = Some([l.min(x), b.min(y), r.max(x), t.max(y)]);
    }
}

impl OutlineBuilder for Extent {
    fn move_to(&mut self, x: f32, y: f32) {
        self.at(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.at(x, y);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.at(x1, y1);
        self.at(x, y);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.at(x1, y1);
        self.at(x2, y2);
        self.at(x, y);
    }
    fn close(&mut self) {}
}

/// The glyphs a color glyph is made of.
struct Layers(Vec<GlyphId>);

impl<'a> colr::Painter<'a> for Layers {
    fn outline_glyph(&mut self, id: GlyphId) {
        self.0.push(id);
    }
    fn paint(&mut self, _: colr::Paint<'a>) {}
    fn push_clip(&mut self) {}
    fn push_clip_box(&mut self, _: colr::ClipBox) {}
    fn pop_clip(&mut self) {}
    fn push_layer(&mut self, _: colr::CompositeMode) {}
    fn pop_layer(&mut self) {}
    fn push_transform(&mut self, _: Transform) {}
    fn pop_transform(&mut self) {}
}

/// How many pixels the letters of `buffer` take, each counted once.
fn ink_needed(ask: &Ask, buffer: &Buffer) -> f32 {
    let Ok(mut face) = Face::parse(&ask.font, ask.index) else {
        return 0.0;
    };
    face.set_variation(Tag::from_bytes(b"wght"), f32::from(ask.weight));
    let scale = ask.size / f32::from(face.units_per_em());
    let outline = |id: GlyphId| {
        let mut e = Extent::default();
        face.outline_glyph(id, &mut e);
        e.0.map_or(0.0, |[l, b, r, t]| {
            ((r - l) * scale + 1.0) * ((t - b) * scale + 1.0)
        })
    };
    let ids: BTreeSet<u16> = buffer
        .layout_runs()
        .flat_map(|r| r.glyphs.iter().map(|g| g.glyph_id))
        .collect();
    let mut all = 0.0;
    for id in ids.into_iter().map(GlyphId) {
        all += outline(id);
        if face.tables().colr.is_some_and(|c| c.is_simple()) {
            let mut layers = Layers(Vec::new());
            face.paint_color_glyph(id, 0, RgbaColor::new(0, 0, 0, 255), &mut layers);
            all += layers.0.into_iter().map(&outline).sum::<f32>();
        }
        if let Some(image) = face.glyph_raster_image(id, ask.size as u16) {
            let png = image.data.starts_with(b"\x89PNG").then(|| {
                let side = |at: usize| {
                    let b = image.data.get(at..at + 4)?.try_into().ok()?;
                    Some(u32::from_be_bytes(b) as f32)
                };
                Some(side(16)? * side(20)?)
            });
            all += png
                .flatten()
                .unwrap_or(f32::from(image.width) * f32::from(image.height));
        }
        if all > INK_MOST {
            break;
        }
    }
    all
}
