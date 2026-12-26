//! Draws text and shapes with Direct2D, which knows the letters of every language.

use crate::picture::{Area, Picture};
use crate::screen::bitmap_info;
use std::ops::Range;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::core::{HSTRING, Interface, Result, w};
use windows_numerics::Vector2;

/// Red, green, blue, and how solid it is from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color(pub u32, pub f32);

/// The colors of an index card, as used for learning words.
pub const CARD: Color = Color(0xFCFCFA, 1.0);
pub const RULE: Color = Color(0xD6453D, 1.0);
pub const INK: Color = Color(0x1C2430, 1.0);
pub const INK_SOFT: Color = Color(0x55606E, 1.0);
pub const MARKER: Color = Color(0xFFD83D, 1.0);

impl Color {
    pub fn fade(self, by: f32) -> Color {
        Color(self.0, self.1 * by)
    }

    fn to_d2d(self) -> D2D1_COLOR_F {
        let part = |shift: u32| (self.0 >> shift & 0xFF) as f32 / 255.0;
        D2D1_COLOR_F {
            r: part(16),
            g: part(8),
            b: part(0),
            a: self.1,
        }
    }
}

/// How text looks. Sizes are for a normal screen.
#[derive(Clone, Copy)]
pub struct Style<'a> {
    pub size: f32,
    pub bold: bool,
    pub color: Color,
    /// Such as "zh-TW". Some letters look different from language to language.
    pub language: &'a str,
}

/// Text that is ready to be drawn.
pub struct Block {
    layout: IDWriteTextLayout,
    color: Color,
    pub width: f32,
    pub height: f32,
}

pub struct Painter {
    factory: ID2D1Factory,
    write: IDWriteFactory,
}

impl Painter {
    pub fn new() -> Result<Painter> {
        unsafe {
            Ok(Painter {
                factory: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
                write: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
            })
        }
    }

    pub fn factory(&self) -> &ID2D1Factory {
        &self.factory
    }

    /// Breaks text into lines that are not wider than `width`.
    pub fn block(&self, text: &str, style: Style, width: f32) -> Result<Block> {
        let weight = if style.bold {
            DWRITE_FONT_WEIGHT_SEMI_BOLD
        } else {
            DWRITE_FONT_WEIGHT_NORMAL
        };
        unsafe {
            let format = self.write.CreateTextFormat(
                w!("Segoe UI"),
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                style.size,
                &HSTRING::from(style.language),
            )?;
            let text: Vec<u16> = text.encode_utf16().collect();
            let layout = self.write.CreateTextLayout(&text, &format, width, 1e6)?;
            // The same for all fonts, so that lines do not jump when languages are mixed.
            let line = (style.size * 1.45).round();
            layout.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, line, line * 0.76)?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            Ok(Block {
                layout,
                color: style.color,
                width: metrics.widthIncludingTrailingWhitespace.ceil(),
                height: metrics.height.ceil(),
            })
        }
    }
}

impl Painter {
    /// Like a block, but what does not fit into some lines is left out.
    pub fn short_block(&self, text: &str, style: Style, width: f32, lines: usize) -> Result<Block> {
        let block = self.block(text, style, width)?;
        let mut metrics = DWRITE_TEXT_METRICS::default();
        unsafe { block.layout.GetMetrics(&mut metrics)? };
        let mut all = vec![DWRITE_LINE_METRICS::default(); metrics.lineCount as usize];
        if all.len() <= lines {
            return Ok(block);
        }
        unsafe { block.layout.GetLineMetrics(Some(&mut all), &mut 0)? };
        let fits: u32 = all[..lines].iter().map(|line| line.length).sum();
        // The sign for that needs some space, too.
        let fits = text.encode_utf16().take(fits.saturating_sub(3) as usize);
        let text = String::from_utf16_lossy(&fits.collect::<Vec<u16>>());
        self.block(&format!("{}\u{2026}", text.trim_end()), style, width)
    }
}

impl Block {
    /// Where a part of the text is, one area for each line. The range counts what Windows calls
    /// letters, which are pieces of UTF-16.
    pub fn areas(&self, part: Range<u32>) -> Result<Vec<Rect>> {
        let mut found = vec![DWRITE_HIT_TEST_METRICS::default(); 8];
        let mut count = 0;
        let length = part.end - part.start;
        unsafe {
            self.layout.HitTestTextRange(
                part.start,
                length,
                0.0,
                0.0,
                Some(&mut found),
                &mut count,
            )?
        };
        let found = found.into_iter().take(count as usize);
        Ok(found
            .map(|f| Rect::new(f.left, f.top, f.width, f.height))
            .collect())
    }
}

/// Something to draw on. Lengths are for a normal screen, and scaled up on a dense one.
pub struct Paper<'a> {
    pub target: &'a ID2D1RenderTarget,
}

impl Paper<'_> {
    fn brush(&self, color: Color) -> Result<ID2D1SolidColorBrush> {
        unsafe { self.target.CreateSolidColorBrush(&color.to_d2d(), None) }
    }

    pub fn fill(&self, area: Rect, corner: f32, color: Color) -> Result<()> {
        let brush = self.brush(color)?;
        unsafe {
            self.target
                .FillRoundedRectangle(&area.round(corner), &brush)
        };
        Ok(())
    }

    pub fn frame(&self, area: Rect, corner: f32, width: f32, color: Color) -> Result<()> {
        let (brush, area) = (self.brush(color)?, area.round(corner));
        unsafe { self.target.DrawRoundedRectangle(&area, &brush, width, None) };
        Ok(())
    }

    pub fn write(&self, block: &Block, x: f32, y: f32) -> Result<()> {
        let brush = self.brush(block.color)?;
        let options = D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT;
        let place = Vector2 { X: x, Y: y };
        unsafe {
            self.target
                .DrawTextLayout(place, &block.layout, &brush, options)
        };
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Rect {
    pub fn new(left: f32, top: f32, width: f32, height: f32) -> Rect {
        Rect {
            left,
            top,
            right: left + width,
            bottom: top + height,
        }
    }

    /// From real dots to lengths on a normal screen.
    pub fn from_dots(area: Area, scale: f32) -> Rect {
        let [left, top, right, bottom] =
            [area.left, area.top, area.right, area.bottom].map(|side| side as f32 / scale);
        Rect {
            left,
            top,
            right,
            bottom,
        }
    }

    pub fn shift(&self, x: f32, y: f32) -> Rect {
        Rect {
            left: self.left + x,
            top: self.top + y,
            right: self.right + x,
            bottom: self.bottom + y,
        }
    }

    pub fn grow(&self, by: f32) -> Rect {
        Rect {
            left: self.left - by,
            top: self.top - by,
            right: self.right + by,
            bottom: self.bottom + by,
        }
    }

    pub fn to_d2d(self) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.left,
            top: self.top,
            right: self.right,
            bottom: self.bottom,
        }
    }

    fn round(self, corner: f32) -> D2D1_ROUNDED_RECT {
        D2D1_ROUNDED_RECT {
            rect: self.to_d2d(),
            radiusX: corner,
            radiusY: corner,
        }
    }
}

/// A picture that can be partly see-through, in the form that windows take.
pub struct Canvas {
    pub width: i32,
    pub height: i32,
    pub dc: HDC,
    bitmap: HBITMAP,
    dots: *mut [u8; 4],
}

impl Canvas {
    /// Draws a picture. The size is in real dots.
    pub fn draw(
        painter: &Painter,
        (width, height): (i32, i32),
        scale: f32,
        draw: impl FnOnce(&Paper) -> Result<()>,
    ) -> Result<Canvas> {
        let format = D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        };
        let properties = D2D1_RENDER_TARGET_PROPERTIES {
            // Small pictures are drawn faster without the graphics card.
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: format,
            dpiX: 96.0 * scale,
            dpiY: 96.0 * scale,
            ..Default::default()
        };
        unsafe {
            let info = bitmap_info(width, height);
            let mut dots = std::ptr::null_mut();
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut dots, None, 0)?;
            let dc = CreateCompatibleDC(None);
            SelectObject(dc, bitmap.into());
            let canvas = Canvas {
                width,
                height,
                dc,
                bitmap,
                dots: dots.cast(),
            };
            let target = painter.factory.CreateDCRenderTarget(&properties)?;
            let all = RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: height,
            };
            target.BindDC(dc, &all)?;
            let target: ID2D1RenderTarget = target.cast()?;
            target.BeginDraw();
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            target.Clear(Some(&Color(0, 0.0).to_d2d()));
            let drawn = draw(&Paper { target: &target });
            target.EndDraw(None, None)?;
            let _ = GdiFlush();
            drawn.map(|()| canvas)
        }
    }

    /// A copy, with the part that is see-through in the fourth byte.
    pub fn picture(&self) -> Picture {
        let count = (self.width * self.height) as usize;
        let dots = unsafe { std::slice::from_raw_parts(self.dots, count) };
        Picture::new(self.width as usize, self.height as usize, dots.to_vec())
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap.into());
        }
    }
}
