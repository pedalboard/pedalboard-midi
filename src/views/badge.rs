//! Status badge of the CM5, next to button D on the left display.

use embedded_graphics::{
    mono_font::{ascii::FONT_7X14, MonoTextStyle},
    pixelcolor::{Gray4, GrayColor},
    prelude::*,
    primitives::{PrimitiveStyleBuilder, Rectangle},
};
use embedded_text::{
    alignment::{HorizontalAlignment, VerticalAlignment},
    style::TextBoxStyleBuilder,
    TextBox,
};

/// D's gap runs x=95..128. The next/prev indicator is above the badge (y=3..20).
const AREA: Rectangle = Rectangle::new(Point::new(99, 22), Size::new(26, 16));

/// Draw the text filled or outlined. An empty text clears the badge.
pub fn draw<D: DrawTarget<Color = Gray4>>(
    display: &mut D,
    text: &str,
    filled: bool,
) -> Result<(), D::Error> {
    let (background, foreground) = if filled {
        (Gray4::WHITE, Gray4::BLACK)
    } else {
        (Gray4::BLACK, Gray4::WHITE)
    };
    let border = if text.is_empty() {
        Gray4::BLACK
    } else {
        Gray4::WHITE
    };
    let style = PrimitiveStyleBuilder::new()
        .fill_color(background)
        .stroke_color(border)
        .stroke_width(1)
        .stroke_alignment(embedded_graphics::primitives::StrokeAlignment::Inside)
        .build();
    AREA.into_styled(style).draw(display)?;

    let textbox_style = TextBoxStyleBuilder::new()
        .alignment(HorizontalAlignment::Center)
        .vertical_alignment(VerticalAlignment::Middle)
        .build();
    let label_style = MonoTextStyle::new(&FONT_7X14, foreground);
    TextBox::with_textbox_style(text, AREA, label_style, textbox_style).draw(display)?;
    Ok(())
}
