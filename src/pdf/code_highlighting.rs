//! Color fixed-pitch listings without replacing the original PDF or DjVu glyphs.
use std::sync::LazyLock;

use regex::Regex;

use super::{CharInfo, ImageData, LineBounds, RenderParams};
use crate::{
    color_mode::color_to_rgb,
    syntax_highlighting::{HighlightedToken, highlight_block},
};

// Bound whitespace reconstructed from large gaps between page columns.
const MAX_INDENT: usize = 80;
// Allow for rounding in glyph positions and OCR word boxes.
const PITCH_TOLERANCE: f32 = 0.08;
const LINE_SPACING_IN_COLUMNS: std::ops::Range<f32> = 0.8..5.5;
const GLYPH_ASPECT_RATIO: std::ops::Range<f32> = 0.28..0.95;

// MuPDF joins the line-number gutter and (in disassemblies) byte columns to
// the same row as the code. Keep both columns in the original page color.
static LISTING_PREFIX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*(?:[0-9]+(?:\s+|$))?(?:[0-9a-fA-F]+:\s+(?:[0-9a-fA-F]{2}\s+)+)?").unwrap()
});

struct Row<'a> {
    line: &'a LineBounds,
    chars: &'a [CharInfo],
    text: String,
    pitch: f32,
}

impl<'a> Row<'a> {
    /// Estimate character width from adjacent glyphs within words.
    fn detect(line: &'a LineBounds) -> Option<Self> {
        let mut text: String = line.chars.iter().map(|ch| ch.c).collect();
        let prefix = LISTING_PREFIX.find(&text)?.end();
        let mut chars = &line.chars[text[..prefix].chars().count()..];
        text.drain(..prefix);
        let first = chars.first()?;
        // Extractors may synthesize spaces across arbitrary gaps.
        let mut advances = chars
            .windows(2)
            .enumerate()
            .filter(|(_, p)| !p[0].c.is_whitespace() && !p[1].c.is_whitespace())
            .map(|(i, p)| (i, p[1].x - p[0].x));
        let pitch = advances
            .next()
            .map_or((line.x1 - first.x) / chars.len() as f32, |(_, dx)| dx);
        if !GLYPH_ASPECT_RATIO.contains(&(pitch / (line.y1 - line.y0))) {
            return None;
        }
        // A run of smaller explanatory text often follows an instruction.
        // A change within a word instead suggests ordinary proportional prose.
        if let Some((i, _)) = advances.find(|(_, dx)| (dx - pitch).abs() > pitch * PITCH_TOLERANCE)
        {
            if i < 3 || !chars[i - 1].c.is_whitespace() {
                return None;
            }
            // Drop the synthetic space before the note as well. Even trailing
            // spaces can change language detection on short snippets.
            chars = &chars[..i - 1];
            text.truncate(text.char_indices().nth(i - 1)?.0);
        }
        Some(Self {
            line,
            chars,
            text,
            pitch,
        })
    }

    fn recolor(
        &self,
        image: &mut ImageData,
        spans: Vec<HighlightedToken>,
        bg: [u8; 3],
        fg: [u8; 3],
    ) {
        // The parser measures UTF-8 bytes; text selection stores glyphs.
        let mut spans = spans.into_iter().peekable();
        for ((byte, c), ch) in self
            .text
            .char_indices()
            .skip_while(|(_, c)| *c == ' ')
            .zip(self.chars)
        {
            while spans.next_if(|s| s.range.end <= byte).is_some() {}
            let Some(span) = spans.peek() else { break };
            if !c.is_whitespace() && span.range.contains(&byte) {
                paint(
                    image,
                    self,
                    ch.x,
                    Ink {
                        bg,
                        fg,
                        color: color_to_rgb(span.foreground).unwrap_or_default().into(),
                    },
                );
            }
        }
    }

    fn adjacent(&self, next: &Self) -> bool {
        let distance = (next.line.y0 - self.line.y0) / self.pitch;
        LINE_SPACING_IN_COLUMNS.contains(&distance)
            && (next.pitch - self.pitch).abs() < self.pitch * PITCH_TOLERANCE
    }
}

pub(super) fn highlight(image: &mut ImageData, lines: &[LineBounds], params: &RenderParams) {
    let bg = rgb(params.black);
    let fg = rgb(params.white);

    let mut rows: Vec<_> = lines.iter().filter_map(Row::detect).collect();
    for block in rows.chunk_by_mut(Row::adjacent) {
        if block.len() < 2 {
            continue;
        }
        // Text extraction drops indentation. Restore it from the glyph positions.
        let left = block
            .iter()
            .map(|row| row.chars[0].x)
            .fold(f32::INFINITY, f32::min);
        for row in block.iter_mut() {
            let indent = ((row.chars[0].x - left) / row.pitch).round() as usize;
            row.text.insert_str(0, &" ".repeat(indent.min(MAX_INDENT)));
        }
        let source: Vec<_> = block.iter().map(|row| row.text.as_str()).collect();
        let Some(colors) = highlight_block(&source, None, bg.into()) else {
            continue;
        };
        for (row, spans) in block.iter().zip(colors) {
            row.recolor(image, spans, bg, fg);
        }
    }
}

fn rgb(color: i32) -> [u8; 3] {
    let [_, r, g, b] = color.to_be_bytes();
    [r, g, b]
}

struct Ink {
    bg: [u8; 3],
    fg: [u8; 3],
    color: [u8; 3],
}

fn paint(image: &mut ImageData, row: &Row<'_>, x: f32, ink: Ink) {
    const VERTICAL_PADDING: f32 = 0.1;
    const CHANNEL_TOLERANCE: f32 = 3.0;
    const INK_COVERAGE: std::ops::RangeInclusive<f32> = 0.01..=1.01;

    let width = image.width_px as usize;
    let n = image.channels as usize;
    let left = x.round() as usize;
    let right = ((x + row.pitch).round() as usize).min(width);
    if left >= right {
        return;
    }
    let pad = (row.line.y1 - row.line.y0) * VERTICAL_PADDING;
    let top = (row.line.y0 - pad).floor() as usize;
    let bottom = ((row.line.y1 + pad).ceil() as usize).min(image.height_px as usize);
    let bg = ink.bg.map(f32::from);
    let fg = ink.fg.map(f32::from);
    // Project the tinted RGB onto the foreground/background gradient to
    // preserve antialiasing and leave publisher colors and illustrations alone.
    let delta = [0, 1, 2].map(|i| fg[i] - bg[i]);
    let norm = delta.iter().map(|d| d * d).sum::<f32>();
    if norm < 1. {
        return;
    }
    for y in top..bottom {
        let start = y * width;
        for px in image.pixels[(start + left) * n..(start + right) * n].chunks_exact_mut(n) {
            if px.get(3) == Some(&0) {
                continue;
            }
            let amount = (0..3)
                .map(|i| (f32::from(px[i]) - bg[i]) * delta[i])
                .sum::<f32>()
                / norm;
            if !INK_COVERAGE.contains(&amount)
                || (0..3).any(|i| {
                    (f32::from(px[i]) - bg[i] - amount * delta[i]).abs() > CHANNEL_TOLERANCE
                })
            {
                continue;
            }
            for i in 0..3 {
                px[i] = (bg[i] + amount * (f32::from(ink.color[i]) - bg[i])).round() as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf::CellSize;

    fn line(text: &str, y: f32) -> LineBounds {
        LineBounds {
            x0: 0.,
            y0: y,
            x1: text.chars().count() as f32 * 6.,
            y1: y + 10.,
            block_id: 0,
            chars: text
                .chars()
                .enumerate()
                .map(|(i, c)| CharInfo {
                    c,
                    x: i as f32 * 6.,
                })
                .collect(),
        }
    }

    fn canvas() -> ImageData {
        ImageData {
            pixels: vec![255; 144 * 32 * 4],
            channels: 4,
            width_px: 144,
            height_px: 32,
            width_cell: 24,
            height_cell: 2,
        }
    }

    fn params() -> RenderParams {
        RenderParams {
            area: ratatui::layout::Rect::new(0, 0, 24, 2),
            cell_size: CellSize::new(6, 16),
            scale: 1.0,
            black: 0,
            white: 0xffffff,
            transparent: true,
            invert_images: false,
        }
    }

    #[test]
    fn strips_listing_gutters_and_keeps_the_first_instruction_position() {
        let mut row = line("1 400540: 53 push %rbx Save", 0.);
        let note = row.chars.len() - 4;
        row.chars[note + 1].x -= 1.;
        let source = Row::detect(&row).unwrap();
        assert_eq!(source.text, "push %rbx");
        assert_eq!(source.chars[0].x, 13. * 6.);
        assert_eq!(Row::detect(&line("x = 1", 12.)).unwrap().pitch, 6.);
        assert!(Row::detect(&line("  12", 0.)).is_none());
    }

    #[test]
    fn rejects_variable_pitch_and_isolated_code_signals() {
        let mut prose = line("variable", 0.);
        prose.chars[2].x += 2.;
        assert!(Row::detect(&prose).is_none());
        let mut prose = line("proportional", 0.);
        prose.chars[5].x += 2.;
        assert!(Row::detect(&prose).is_none());
        let mut wide = line("wide", 0.);
        wide.chars[1].x = 12.;
        assert!(Row::detect(&wide).is_none());
        let mut image = canvas();
        let original = image.pixels.clone();
        let lines = [
            line("int x = 3;", 0.),
            line("some text", 40.),
            line("more text", 52.),
        ];
        highlight(&mut image, &lines, &params());
        assert_eq!(image.pixels, original);
    }

    #[test]
    fn maps_utf8_tokens_to_glyphs_and_leaves_line_numbers_untouched() {
        let lines = [line("1 def double(n):", 0.), line("2 return 'λ' + 42", 14.)];
        let mut image = canvas();
        highlight(&mut image, &lines, &params());
        let pixel = |x: usize, y: usize| {
            let offset = (y * 144 + x) * 4;
            &image.pixels[offset..offset + 4]
        };
        assert_eq!(pixel(0, 0), [255; 4]);
        assert_ne!(pixel(12, 0), [255; 4]);
        assert_eq!(pixel(30, 0), [255; 4]);
        assert_ne!(pixel(90, 14), [255; 4]);
        assert_eq!(pixel(102, 14), [255; 4]);
    }

    #[test]
    fn colors_literals_after_unstyled_identifiers() {
        let lines = [
            line("def double(n):", 0.),
            line("n = 123", 12.),
            line("return n + n", 24.),
        ];
        let mut image = canvas();
        highlight(&mut image, &lines, &params());
        let second = &image.pixels[12 * 144 * 4..];
        assert_eq!(second[..4], [255; 4]);
        assert_ne!(second[24 * 4..25 * 4], [255; 4]);
    }

    #[test]
    fn preserves_alpha_background_and_existing_colors_at_page_edges() {
        let bounds = line("int", -2.);
        let row = Row::detect(&bounds).unwrap();
        let mut image = canvas();
        image.pixels[..16].copy_from_slice(&[
            255, 255, 255, 0, 0, 0, 0, 255, 255, 0, 0, 255, 128, 128, 128, 127,
        ]);
        let ink = Ink {
            bg: [0; 3],
            fg: [255; 3],
            color: [0, 255, 0],
        };
        paint(&mut image, &row, 145., Ink { ..ink });
        paint(&mut image, &row, 0., Ink { fg: [0; 3], ..ink });
        assert_eq!(image.pixels[12..16], [128, 128, 128, 127]);
        paint(&mut image, &row, 0., ink);
        assert_eq!(
            image.pixels[..16],
            [
                255, 255, 255, 0, 0, 0, 0, 255, 255, 0, 0, 255, 0, 128, 0, 127
            ]
        );
        assert_eq!(image.pixels[16..20], [0, 255, 0, 255]);
    }
}
