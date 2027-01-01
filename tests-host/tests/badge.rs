// Host-side tests for src/views/badge.rs

#[path = "../../src/views/badge.rs"]
mod badge;

use embedded_graphics::{pixelcolor::Gray4, prelude::*, primitives::Rectangle};

/// Draws the badge over a grey background and returns the pixels of its area.
fn render(text: &str, filled: bool) -> Vec<Gray4> {
    struct Screen(Vec<Gray4>);
    impl OriginDimensions for Screen {
        fn size(&self) -> Size {
            Size::new(128, 128)
        }
    }
    impl DrawTarget for Screen {
        type Color = Gray4;
        type Error = core::convert::Infallible;
        fn draw_iter<I: IntoIterator<Item = Pixel<Gray4>>>(
            &mut self,
            pixels: I,
        ) -> Result<(), Self::Error> {
            for Pixel(p, color) in pixels {
                self.0[(p.y * 128 + p.x) as usize] = color;
            }
            Ok(())
        }
    }
    let grey = Gray4::new(5);
    let mut screen = Screen(vec![grey; 128 * 128]);
    badge::draw(&mut screen, text, filled).unwrap();
    let area = Rectangle::new(Point::new(99, 22), Size::new(26, 16));
    for y in 0..128 {
        for x in 0..128 {
            let inside = area.contains(Point::new(x, y));
            assert!(inside || screen.0[(y * 128 + x) as usize] == grey, "drew at {x},{y}");
        }
    }
    area.points().map(|p| screen.0[(p.y * 128 + p.x) as usize]).collect()
}

fn white(pixels: &[Gray4]) -> usize {
    pixels.iter().filter(|p| **p == Gray4::new(15)).count()
}

#[test]
fn empty_text_clears_the_badge() {
    assert!(render("", false).iter().all(|p| *p == Gray4::new(0)));
}

#[test]
fn badges_differ() {
    let all = [("GIG", true), ("GIG", false), ("...", false), ("!", true)];
    let images: Vec<_> = all.iter().map(|(text, filled)| render(text, *filled)).collect();
    for (i, image) in images.iter().enumerate() {
        assert!(images[..i].iter().all(|other| other != image));
    }
    assert!(white(&images[0]) > image_half(), "filled");
    assert!(white(&images[1]) < image_half(), "outlined");
}

fn image_half() -> usize {
    26 * 16 / 2
}
