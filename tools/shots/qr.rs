// qr.rs: the QR code of a web address as an SVG. shots/web.sh builds it with the library the app uses.
use qrcode::{Color, EcLevel, QrCode};

fn main() {
    let code = QrCode::with_error_correction_level(std::env::args().nth(1).expect("an address"), EcLevel::M).unwrap();
    let n = code.width();
    let dots: String = code.to_colors().iter().enumerate().filter(|(_, c)| **c == Color::Dark).map(|(i, _)| format!("M{} {}h1v1h-1z", i % n, i / n)).collect();
    println!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-2 -2 {0} {0}" shape-rendering="crispEdges"><path d="{dots}"/></svg>"#, n + 4);
}
