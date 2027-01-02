//! Draws a ticket as black dots. Cheap printers often have no Chinese letters,
//! or need other settings for each model, so nothing is left to the printer.
//! The preview on screen is the same picture.

use std::sync::OnceLock;

use ab_glyph::{Font, FontRef, GlyphId, PxScale, ScaleFont, point};

use crate::{Kind, Language, Line, Mark, Marks, Ticket, words::Word};

/// 80 mm paper.
pub const WIDE: u32 = 576;
/// 58 mm paper.
pub const NARROW: u32 = 384;

/// A strip of paper. One bit for each dot, 1 is black, rows padded to bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paper {
    pub width: u32,
    pub height: u32,
    bits: Vec<u8>,
}

impl Paper {
    fn blank(width: u32) -> Self {
        Self { width, height: 0, bits: vec![] }
    }

    pub const fn row_bytes(&self) -> usize {
        self.width.div_ceil(8) as usize
    }

    /// The rows from `from`, at most `count` of them, as a printer wants them.
    pub fn rows(&self, from: u32, count: u32) -> &[u8] {
        let row = self.row_bytes();
        let end = from.saturating_add(count).min(self.height) as usize;
        &self.bits[(from as usize * row).min(end * row)..end * row]
    }

    pub fn is_black(&self, x: u32, y: u32) -> bool {
        x < self.width
            && y < self.height
            && self.bits[y as usize * self.row_bytes() + (x / 8) as usize] & (0x80 >> (x % 8)) != 0
    }

    fn grow_to(&mut self, height: u32) {
        if height > self.height {
            self.height = height;
            self.bits.resize(height as usize * self.row_bytes(), 0);
        }
    }

    fn set(&mut self, x: i32, y: i32, is_black: bool) {
        let (Ok(x), Ok(y)) = (u32::try_from(x), u32::try_from(y)) else {
            return;
        };
        if x >= self.width || y >= self.height {
            return;
        }
        let at = y as usize * self.row_bytes() + (x / 8) as usize;
        let bit = 0x80 >> (x % 8);
        if is_black { self.bits[at] |= bit } else { self.bits[at] &= !bit }
    }

    fn fill(&mut self, x: i32, y: i32, width: u32, height: u32) {
        for row in 0..height as i32 {
            for column in 0..width as i32 {
                self.set(x + column, y + row, true);
            }
        }
    }

    /// The same picture for a screen.
    pub fn to_png(&self) -> Vec<u8> {
        let mut file = vec![];
        let mut encoder = png::Encoder::new(&mut file, self.width, self.height.max(1));
        encoder.set_color(png::ColorType::Grayscale);
        encoder.set_depth(png::BitDepth::One);
        // In a picture 1 is white.
        let mut data: Vec<u8> = self.bits.iter().map(|byte| !byte).collect();
        data.resize(self.row_bytes() * self.height.max(1) as usize, 0xff);
        // Writing to memory can't fail, and the sizes are right by construction.
        let written = encoder.write_header().and_then(|mut w| w.write_image_data(&data));
        if written.is_err() {
            return vec![];
        }
        file
    }
}

fn font() -> &'static FontRef<'static> {
    static FONT: OnceLock<FontRef<'static>> = OnceLock::new();
    FONT.get_or_init(|| {
        const FILE: &[u8] = include_bytes!("../assets/NotoSansCJKsc-Medium-subset.otf");
        // The file is part of the program, and every test draws with it.
        FontRef::try_from_slice(FILE).expect("the built-in font can be read")
    })
}

/// A letter size. Bold is drawn twice, one dot apart: one font file is enough.
#[derive(Clone, Copy)]
struct Style {
    size: f32,
    is_bold: bool,
}

impl Style {
    fn scale(self) -> PxScale {
        // The size of a letter's box; the font's own line is taller.
        let font = font();
        let height = font.height_unscaled() / font.units_per_em().unwrap_or(1000.0);
        PxScale::from(self.size * height)
    }

    fn line_height(self) -> u32 {
        (self.size * 1.3).ceil() as u32
    }

    fn width(self, text: &str) -> f32 {
        let font = font().as_scaled(self.scale());
        text.chars().map(|c| font.h_advance(glyph(c))).sum()
    }
}

/// What can't be drawn becomes a box, so nobody misses that it was there.
fn glyph(letter: char) -> GlyphId {
    let id = font().glyph_id(letter);
    if id.0 == 0 { font().glyph_id('□') } else { id }
}

/// Written by people, so it may hold line breaks, emoji and worse.
fn clean(text: &str) -> String {
    let words = text.split(|c: char| c.is_whitespace() || c.is_control());
    let joiner = |c: &char| !matches!(c, '\u{200b}'..='\u{200f}' | '\u{fe00}'..='\u{fe0f}');
    words.filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ").chars().filter(joiner).collect()
}

const fn can_break_around(letter: char) -> bool {
    matches!(letter, '\u{2e80}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{ff00}'..='\u{ffef}')
}

/// Breaks between words, or anywhere between Chinese letters. A word that is
/// longer than the paper is broken where it ends.
fn wrap(text: &str, style: Style, width: f32) -> Vec<String> {
    let mut pieces: Vec<String> = vec![];
    for letter in clean(text).chars() {
        let starts = match pieces.last().and_then(|piece| piece.chars().last()) {
            None => true,
            Some(before) => before == ' ' || can_break_around(before) || can_break_around(letter),
        };
        // Chinese commas and stops never begin a line.
        let sticks = matches!(letter, '，' | '。' | '、' | '）' | '：' | '！' | '？' | ' ');
        match pieces.last_mut() {
            Some(piece) if !starts || sticks => piece.push(letter),
            _ => pieces.push(letter.to_string()),
        }
    }
    let mut lines: Vec<String> = vec![];
    let mut line = String::new();
    for piece in pieces {
        if style.width(&format!("{line}{}", piece.trim_end())) <= width {
            line.push_str(&piece);
            continue;
        }
        if !line.is_empty() {
            lines.push(std::mem::take(&mut line));
        }
        for letter in piece.chars() {
            if !line.is_empty() && style.width(&format!("{line}{letter}")) > width {
                lines.push(std::mem::take(&mut line));
            }
            line.push(letter);
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines.iter().map(|line| line.trim_end().to_owned()).collect()
}

struct Pen {
    paper: Paper,
    y: u32,
    /// Letter sizes for 80 mm paper, made a little smaller on 58 mm.
    shrink: f32,
}

const MARGIN: i32 = 4;

impl Pen {
    fn style(&self, size: f32, is_bold: bool) -> Style {
        Style { size: (size * self.shrink).round(), is_bold }
    }

    fn room(&self, left: i32) -> f32 {
        (self.paper.width as i32 - left - MARGIN) as f32
    }

    fn write_at(&mut self, x: i32, text: &str, style: Style, is_white: bool) {
        let font = font().as_scaled(style.scale());
        let extra = (font.height() - style.line_height() as f32) / 2.0;
        let base = self.y as f32 + font.ascent() - extra;
        let mut x = x as f32;
        for letter in text.chars() {
            let id = glyph(letter);
            let placed = id.with_scale_and_position(style.scale(), point(x, base));
            x += font.h_advance(id);
            let Some(outline) = font.font.outline_glyph(placed) else {
                continue;
            };
            let corner = outline.px_bounds().min;
            let paper = &mut self.paper;
            outline.draw(|dx, dy, ink| {
                if ink < 0.5 {
                    return;
                }
                let (x, y) = (corner.x as i32 + dx as i32, corner.y as i32 + dy as i32);
                paper.set(x, y, !is_white);
                if style.is_bold {
                    paper.set(x + 1, y, !is_white);
                }
            });
        }
    }

    fn take(&mut self, height: u32) -> u32 {
        self.paper.grow_to(self.y + height);
        height
    }

    /// Text that wraps. Returns where its rows are.
    fn text(&mut self, left: i32, text: &str, style: Style) -> Vec<(u32, u32)> {
        let mut rows = vec![];
        for line in wrap(text, style, self.room(left)) {
            let height = self.take(style.line_height());
            self.write_at(left, &line, style, false);
            rows.push((self.y, style.width(&line).ceil() as u32));
            self.y += height;
        }
        rows
    }

    fn pair(&mut self, left: &str, right: &str, style: Style) {
        let right_at = self.paper.width as i32 - MARGIN - style.width(right).ceil() as i32;
        if style.width(left) + 16.0 > (right_at - MARGIN) as f32 {
            self.text(MARGIN, left, style);
            self.text(MARGIN, right, style);
            return;
        }
        let height = self.take(style.line_height());
        self.write_at(MARGIN, left, style, false);
        self.write_at(right_at, right, style, false);
        self.y += height;
    }

    /// White on black across the paper: seen from the other side of a stove.
    fn banner(&mut self, text: &str, size: f32) {
        let style = self.style(size, true);
        for line in wrap(text, style, self.room(MARGIN)) {
            let height = self.take(style.line_height() + 8);
            self.paper.fill(0, self.y as i32, self.paper.width, height);
            let x = (self.paper.width as i32 - style.width(&line) as i32) / 2;
            self.y += 4;
            self.write_at(x, &line, style, true);
            self.y += height - 4;
        }
        self.gap(8);
    }

    fn rule(&mut self, thickness: u32) {
        self.gap(8);
        self.take(thickness);
        self.paper.fill(0, self.y as i32, self.paper.width, thickness);
        self.y += thickness;
        self.gap(8);
    }

    fn gap(&mut self, height: u32) {
        self.take(height);
        self.y += height;
    }
}

/// Draws a ticket on paper of this width, normally `WIDE` or `NARROW`.
pub fn draw(ticket: &Ticket, marks: Marks, width: u32) -> Paper {
    let shrink = if width < 480 { 0.8 } else { 1.0 };
    let mut pen = Pen { paper: Paper::blank(width.clamp(200, 1_200)), y: 0, shrink };
    let say = |word: Word| word.in_language(ticket.language);
    let station = clean(&ticket.station);
    let station = if station.is_empty() { say(Word::Kitchen).to_owned() } else { station };

    if marks.is_duplicate {
        pen.banner(say(Word::Duplicate), 38.0);
    }
    if marks.is_copy {
        pen.banner(say(Word::Copy), 38.0);
    }
    if marks.is_backup {
        pen.banner(&format!("{} {}", say(Word::Backup), station.to_uppercase()), 38.0);
    }
    match ticket.kind {
        Kind::Void => pen.banner(say(Word::Void), 52.0),
        Kind::Change => pen.banner(say(Word::Changed), 38.0),
        Kind::Test => pen.banner(say(Word::Test), 38.0),
        Kind::Order => {}
    }
    if ticket.is_rush && ticket.kind != Kind::Void {
        pen.banner(say(Word::Rush), 52.0);
    }

    let small = pen.style(26.0, false);
    pen.pair(&station, &clean(&ticket.ordered_at), small);
    if ticket.kind == Kind::Test {
        pen.rule(3);
        let body = pen.style(32.0, false);
        for language in [Language::En, Language::Ms, Language::Zh] {
            pen.text(MARGIN, Word::TestBody.in_language(language), body);
            pen.gap(6);
        }
        pen.rule(3);
        pen.gap(8);
        return pen.paper;
    }
    let table = clean(&ticket.table);
    let huge = pen.style(60.0, true);
    if ticket.is_takeaway {
        pen.text(MARGIN, &table, huge);
    } else {
        pen.text(MARGIN, &format!("{} {table}", say(Word::Table)), huge);
    }
    pen.text(MARGIN, &format!("{} #{}", say(Word::Order), ticket.order_number), small);
    pen.rule(3);

    for (at, line) in ticket.lines.iter().enumerate() {
        if at > 0 {
            pen.gap(10);
        }
        dish(&mut pen, line, ticket.language);
    }
    let words = pen.style(30.0, true);
    for (label, text) in [(Word::Reason, &ticket.reason), (Word::Note, &ticket.note)] {
        if !clean(text).is_empty() {
            pen.rule(1);
            pen.text(MARGIN, &format!("{} {text}", say(label)), words);
        }
    }
    pen.rule(3);
    pen.gap(8);
    pen.paper
}

fn dish(pen: &mut Pen, line: &Line, language: Language) {
    let name = pen.style(44.0, true);
    let count = format!("{} × ", line.quantity);
    let left = MARGIN + name.width(&count).ceil() as i32;
    pen.take(name.line_height());
    pen.write_at(MARGIN, &count, name, false);
    let rows = pen.text(left, &line.name, name);
    let details = pen.style(30.0, false);
    if line.mark == Mark::Struck {
        for (at, (y, width)) in rows.iter().enumerate() {
            let from = if at == 0 { MARGIN } else { left };
            let length = (left - from) as u32 + width;
            pen.paper.fill(from, (y + name.line_height() / 2) as i32 - 2, length, 5);
        }
        pen.text(left, Word::DontMake.in_language(language), details);
        return;
    }
    if line.mark != Mark::None {
        let word = if line.mark == Mark::Added { Word::New } else { Word::Edited };
        let mut word = word.in_language(language).to_owned();
        if line.was > 0 {
            // "3 ×" alone could mean three more.
            word = format!("{word} · {} {} ×", Word::Was.in_language(language), line.was);
        }
        let label = pen.style(26.0, true);
        let width = label.width(&word).ceil() as u32 + 16;
        let height = pen.take(label.line_height());
        pen.paper.fill(left, pen.y as i32, width, height);
        pen.write_at(left + 8, &word, label, true);
        pen.y += height;
    }
    for detail in &line.details {
        pen.text(left, &format!("+ {detail}"), details);
    }
    if !clean(&line.note).is_empty() {
        let note = pen.style(32.0, true);
        pen.text(left, &format!("» {}", line.note), note);
    }
}

/// For a ticket that this program is too old to read.
pub fn draw_needs_update(width: u32) -> Paper {
    let mut pen = Pen { paper: Paper::blank(width), y: 0, shrink: 1.0 };
    let body = pen.style(32.0, true);
    for language in [Language::En, Language::Ms, Language::Zh] {
        pen.text(MARGIN, Word::Update.in_language(language), body);
        pen.gap(6);
    }
    pen.paper
}
