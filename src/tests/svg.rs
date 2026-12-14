#[cfg(feature = "svg")]
#[test]
fn it_embeds_an_image_via_data_uri() {
    use crate::convert::svg::SvgBuilder;
    use crate::convert::Builder;
    use crate::{QRBuilder, ECL};

    let image_base64 = "iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAIAAACQkWg2AAAAFUlEQVR4AWP4oyVDEhrGGkY1jGoAABACQhA+7XDPAAAAAElFTkSuQmCC";
    let data_uri = format!("data:image/png;base64,{image_base64}");

    let qrcode = QRBuilder::new("https://example.com/")
        .ecl(ECL::H)
        .build()
        .unwrap();

    let svg = SvgBuilder::default()
        .image(data_uri.clone())
        .to_str(&qrcode);

    let expected_href = format!(r#"href="{data_uri}""#);
    assert!(svg.contains(&expected_href));
}

#[cfg(feature = "svg")]
#[test]
fn check_svg_is_not_inverted() {
    use crate::convert::svg::SvgBuilder;
    use crate::convert::Builder;
    use crate::{QRBuilder, Version, ECL};

    let qrcode = QRBuilder::new("Test")
        .ecl(ECL::M)
        .version(Version::V01)
        .build()
        .unwrap();

    const MARGIN: usize = 4;
    let svg = SvgBuilder::default().margin(MARGIN).to_str(&qrcode);

    let size = qrcode.size;
    for y in 0..size {
        for x in 0..size {
            let index = y * size + x;
            let expected = qrcode.data[index];
            if expected.value() {
                let expected = format!(r#"M{x},{y}"#, x = x + MARGIN, y = y + MARGIN);
                assert!(svg.contains(&expected));
            }
        }
    }
}

#[cfg(feature = "svg")]
#[test]
fn square_paths_use_crisp_edges() {
    use crate::convert::svg::SvgBuilder;
    use crate::convert::{Builder, Shape};
    use crate::QRBuilder;

    const CRISP: &str = r#"shape-rendering="crispEdges""#;

    let qrcode = QRBuilder::new("https://example.com/").build().unwrap();

    // Default shape is square
    let svg = SvgBuilder::default().to_str(&qrcode);
    assert_eq!(svg.matches(CRISP).count(), 1);

    let svg = SvgBuilder::default().shape(Shape::Square).to_str(&qrcode);
    assert_eq!(svg.matches(CRISP).count(), 1);

    // Anti-aliasing is kept for non axis-aligned shapes
    for shape in [Shape::Circle, Shape::RoundedSquare, Shape::Diamond] {
        let svg = SvgBuilder::default().shape(shape).to_str(&qrcode);
        assert!(!svg.contains(CRISP));
    }

    // Only the square layer gets it when shapes are combined
    let svg = SvgBuilder::default()
        .shape(Shape::Square)
        .shape(Shape::Circle)
        .to_str(&qrcode);
    assert_eq!(svg.matches(CRISP).count(), 1);
}

/// Regression: user-provided strings were written into the SVG unescaped.
#[cfg(feature = "svg")]
mod escaping {
    use crate::QRBuilder;

    #[cfg(feature = "svg")]
    #[test]
    fn svg_escapes_image_href() {
        use crate::convert::{svg::SvgBuilder, Builder};
        let qr = QRBuilder::new("hi").build().unwrap();
        let svg = SvgBuilder::default()
            .image(r#"https://x.com/a.png?a=1&b="2"<'>"#.to_string())
            .to_str(&qr);
        assert!(
            svg.contains(r#"href="https://x.com/a.png?a=1&amp;b=&quot;2&quot;&lt;&apos;&gt;""#),
            "{svg}"
        );
    }

    #[cfg(feature = "svg")]
    #[test]
    fn svg_escapes_colors() {
        use crate::convert::{svg::SvgBuilder, Builder, Shape};
        let qr = QRBuilder::new("hi").build().unwrap();
        let svg = SvgBuilder::default()
            .background_color(r#"red"/><script>"#)
            .module_color("a&b")
            .shape_color(Shape::Circle, "<c>")
            .image("x".to_string())
            .image_background_color("'")
            .to_str(&qr);
        assert!(!svg.contains("<script>"), "{svg}");
        assert!(
            svg.contains(r#"fill="red&quot;/&gt;&lt;script&gt;""#),
            "{svg}"
        );
        assert!(svg.contains(r#"fill="&lt;c&gt;""#), "{svg}");
        assert!(svg.contains(r#"fill="&apos;""#), "{svg}");
    }
}

/// The rounded square stroke is chosen from the shape, not a function pointer.
#[cfg(feature = "svg")]
mod rounded_square {
    use crate::QRBuilder;

    #[cfg(feature = "svg")]
    #[test]
    fn svg_rounded_square_stroke_only_for_that_shape() {
        use crate::convert::{svg::SvgBuilder, Builder, Shape};
        let qr = QRBuilder::new("hi").build().unwrap();
        let svg = SvgBuilder::default()
            .shape(Shape::Square)
            .shape(Shape::RoundedSquare)
            .to_str(&qr);
        assert_eq!(svg.matches("stroke-width").count(), 1, "{svg}");
        let svg = SvgBuilder::default().shape(Shape::Circle).to_str(&qr);
        assert!(!svg.contains("stroke-width"));
    }
}

#[cfg(feature = "svg")]
mod write_command {
    use crate::convert::Shape;
    use crate::Module;

    /// The allocation-free writer emits exactly what the public
    /// `ModuleFunction` of each shape returns
    #[test]
    fn matches_module_functions() {
        let shapes = [
            Shape::Square,
            Shape::Circle,
            Shape::RoundedSquare,
            Shape::Vertical,
            Shape::Horizontal,
            Shape::Diamond,
            Shape::Command(|y, x, _| format!("custom {y} {x}")),
        ];
        let module = Module::data(Module::DARK);

        for shape in shapes {
            for (y, x) in [(0, 0), (4, 9), (10, 99), (184, 1000), (usize::MAX - 1, 7)] {
                let mut out = String::from("prefix");
                shape.write_command(&mut out, y, x, module);
                assert_eq!(
                    out,
                    format!("prefix{}", (*shape)(y, x, module)),
                    "{shape:?} {y} {x}"
                );
            }
        }
    }
}
