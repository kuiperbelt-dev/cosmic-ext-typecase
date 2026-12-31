//! Pictures of printers and scanners, in the theme's colors.
//!
//! An app says what the device has and gets the picture. Nothing here talks to a device or a
//! server, and nothing guesses: a part that is not named is not drawn.
//!
//! Every picture is [`RATIO`] times as high as it is wide. Printers stay clear down to 48 wide.

use std::fmt::Write as _;

use cosmic::iced::{Color, Length};
use cosmic::widget;
use cosmic::{Element, theme};

/// How high a picture is for its width.
pub const RATIO: f32 = 84.0 / 120.0;

/// One supply a printer prints with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ink {
    Black,
    Cyan,
    Magenta,
    Yellow,
    /// Any other color, as red, green and blue.
    Other(u8, u8, u8),
}

/// An office or home printer, by the parts it has.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Printer {
    /// A glass with a lid on top.
    pub scanner: bool,
    /// A feeder on the lid. It is drawn only with `scanner`.
    pub feeder: bool,
    /// Paper goes in at the back.
    pub rear: bool,
    /// A paper drawer at the front.
    pub drawer: bool,
    /// Pages come out on top. With a scanner there, they are drawn in front.
    pub top_out: bool,
    /// One window for each, left to right in this order.
    pub inks: Vec<Ink>,
    /// The page coming out in front is a color picture.
    pub color: bool,
}

/// A scanner, by the way it takes paper.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scanner {
    Glass,
    /// Glass with a feeder.
    Both,
    /// A feeder that takes a stack.
    Stack,
    /// A feeder that takes one sheet at a time.
    Sheet,
    /// A printer with a scanner.
    AllInOne,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Device {
    Printer(Printer),
    /// A printer for a roll of labels or receipts.
    LabelPrinter,
    PhotoPrinter,
    /// A printer for wide rolls, on legs.
    LargeFormatPrinter,
    Scanner(Scanner),
}

/// How many ink windows fit beside the printer's display.
const INKS: usize = 8;

fn scanner_drawing(scanner: Scanner) -> &'static str {
    match scanner {
        Scanner::Glass => include_str!("../art/glass.svg"),
        Scanner::Both => include_str!("../art/both.svg"),
        Scanner::Stack => include_str!("../art/stack.svg"),
        Scanner::Sheet => include_str!("../art/sheet.svg"),
        Scanner::AllInOne => include_str!("../art/allinone.svg"),
    }
}

/// Lines of writing on a page.
fn writing(svg: &mut String, x: u32, y: u32, width: u32, lines: u32) {
    for i in 0..lines {
        let length = if i % 2 == 0 { width } else { width * 65 / 100 };
        let _ = write!(
            svg,
            r#"<path d="M{x} {}h{length}" stroke="{{line}}" stroke-width="1.5"/>"#,
            y + i * 5
        );
    }
}

fn printer_drawing(printer: &Printer) -> String {
    let scan = printer.scanner;
    let top: u32 = if scan { 34 } else { 30 };
    // A lid would hide pages lying on top.
    let top_out = printer.top_out && !scan;
    let mut s = String::from(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 84" fill="none">"#,
    );
    if printer.rear {
        let _ = write!(
            s,
            r#"<path d="M36 4h48v{}h-48z" fill="{{paper}}" stroke="{{line}}"/>"#,
            top - 2
        );
        if !scan {
            writing(&mut s, 42, 10, 36, 3);
        }
    }
    if top_out {
        let _ = write!(
            s,
            r#"<path d="M36 {}l5-15h38l5 15z" fill="{{paper}}" stroke="{{line}}"/>"#,
            top + 1
        );
        writing(&mut s, 45, top - 10, 30, 2);
    }
    if scan {
        if printer.feeder {
            // Its tray stands out against the paper behind it.
            let tray = if printer.rear { "{shade}" } else { "{paper}" };
            let _ = write!(
                s,
                r#"<path d="M40 16l44-7 4 4-42 9z" fill="{tray}" stroke="{{line}}"/><rect x="18" y="13" width="34" height="13" rx="5" fill="{{body}}"/><path d="M47 17v5" stroke="{{dark}}" stroke-width="2" stroke-linecap="round"/>"#
            );
        }
        s.push_str(r#"<rect x="14" y="27" width="92" height="12" fill="{dark}"/><rect x="12" y="23" width="96" height="8" rx="3" fill="{body}"/><rect x="15" y="31" width="90" height="2.5" fill="{accent}" opacity=".6"/>"#);
    }
    let _ = write!(
        s,
        r#"<rect x="12" y="{top}" width="96" height="{}" rx="6" fill="{{body}}"/>"#,
        76 - top
    );
    if top_out {
        let _ = write!(
            s,
            r#"<path d="M32 {}h56" stroke="{{dark}}" stroke-width="3" stroke-linecap="round"/>"#,
            top + 3
        );
    }
    let _ = write!(
        s,
        r#"<circle cx="99" cy="{}" r="2.6" fill="{{accent}}"/>"#,
        top + 7
    );
    if scan {
        let _ = write!(
            s,
            r#"<rect x="72" y="{}" width="20" height="7" rx="1.5" fill="{{dark}}"/>"#,
            top + 4
        );
    }
    if printer.drawer {
        s.push_str(r#"<path d="M12 60h96v10a6 6 0 0 1-6 6H18a6 6 0 0 1-6-6z" fill="{shade}"/><rect x="48" y="65" width="24" height="4" rx="2" fill="{dark}"/>"#);
    }
    if !top_out {
        let (y, length) = if printer.drawer { (48, 14) } else { (54, 22) };
        let _ = write!(
            s,
            r#"<rect x="30" y="{y}" width="60" height="5" rx="2" fill="{{dark}}"/><path d="M36 {}h48l4 {length}H32z" fill="{{paper}}" stroke="{{line}}"/>"#,
            y + 3
        );
        if printer.color {
            let _ = write!(
                s,
                r##"<path d="M43 {}l8-7 6 5 6-6 12 8z" fill="#2f9e6e"/><circle cx="50" cy="{}.5" r="2" fill="#e8c21a"/>"##,
                y + 15,
                y + 7
            );
        } else {
            writing(&mut s, 43, y + 9, 32, 2);
        }
    }
    for (i, ink) in printer.inks.iter().take(INKS).enumerate() {
        let color = match ink {
            Ink::Black => "#111111".to_owned(),
            Ink::Cyan => "#00a5c8".to_owned(),
            Ink::Magenta => "#d0388f".to_owned(),
            Ink::Yellow => "#e8c21a".to_owned(),
            Ink::Other(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
        };
        let _ = write!(
            s,
            r#"<rect x="{}" y="{}" width="4.4" height="10" rx="1.2" fill="{color}"/>"#,
            18 + i * 6,
            top + 5
        );
    }
    s.push_str("</svg>");
    s
}

fn hex(color: Color) -> String {
    let [r, g, b, _] = color.into_rgba8();
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn mix(a: Color, b: Color, part: f32) -> Color {
    let at = |a: f32, b: f32| a * part + b * (1.0 - part);
    Color::from_rgb(at(a.r, b.r), at(a.g, b.g), at(a.b, b.b))
}

fn lighter(a: Color, b: Color) -> Color {
    let weight = |c: Color| c.r + c.g + c.b;
    if weight(a) > weight(b) { a } else { b }
}

/// The drawing with its colors put in.
fn colored(drawing: &str, colors: &[(&str, Color)]) -> String {
    colors
        .iter()
        .fold(drawing.to_owned(), |svg, &(name, color)| {
            svg.replace(&format!("{{{name}}}"), &hex(color))
        })
}

/// The picture of `device`, `width` wide; `off` when it is not there, which fades it.
pub fn picture<'a, M: 'a>(device: &Device, width: f32, off: bool) -> Element<'a, M> {
    let drawing = match device {
        Device::Printer(printer) => printer_drawing(printer),
        Device::LabelPrinter => include_str!("../art/label.svg").to_owned(),
        Device::PhotoPrinter => include_str!("../art/photo.svg").to_owned(),
        Device::LargeFormatPrinter => include_str!("../art/large-format.svg").to_owned(),
        Device::Scanner(scanner) => scanner_drawing(*scanner).to_owned(),
    };
    let printer = !matches!(device, Device::Scanner(_));

    let theme = theme::active();
    let cosmic = theme.cosmic();
    let (on, ground): (Color, Color) = (cosmic.on_bg_color().into(), cosmic.bg_color().into());
    // The palette runs from one end of black and white to the other, whichever the theme.
    let palette = &cosmic.palette;
    let paper = lighter(palette.neutral_0.into(), palette.neutral_10.into());
    let fade = if off { 0.45 } else { 1.0 };
    let part = |p: f32| mix(on, ground, p * fade);
    let accent: Color = cosmic.accent_color().into();
    // On a light ground a printer's body is light gray; a scanner's stays dark.
    let (body, shade, dark) = if printer && !cosmic.is_dark {
        (0.30, 0.45, 0.63)
    } else {
        (0.74, 0.52, 0.34)
    };
    let mut svg = colored(
        &drawing,
        &[
            ("paper", mix(paper, ground, fade)),
            ("line", part(0.55)),
            ("body", part(body)),
            ("shade", part(shade)),
            ("dark", part(dark)),
            ("accent", mix(accent, ground, fade)),
        ],
    );
    // The inks and the printed picture keep their own colors, so a printer fades as a whole too.
    if off && printer {
        svg = svg.replacen("<svg ", r#"<svg opacity=".6" "#, 1);
    }
    widget::svg(widget::svg::Handle::from_memory(svg.into_bytes()))
        .width(Length::Fixed(width))
        .height(Length::Fixed(width * RATIO))
        .into()
}
