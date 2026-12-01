//! Tray icon images: embedded PNGs decoded to RGBA.

/// A decoded icon: 8-bit RGBA rows, top to bottom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rgba {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// An embedded PNG. `template` images are black glyphs that macOS tints for
/// light and dark menu bars.
#[derive(Debug, Clone, Copy, Eq)]
pub struct Asset {
    pub png: &'static [u8],
    pub template: bool,
}

/// Embedded files are compared by address, not content.
impl PartialEq for Asset {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.png, other.png) && self.template == other.template
    }
}

impl Asset {
    pub fn decode(&self) -> Result<Rgba, String> {
        let mut decoder = png::Decoder::new(std::io::Cursor::new(self.png));
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
        let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
        let size = reader
            .output_buffer_size()
            .ok_or("icon too large".to_owned())?;
        let mut pixels = vec![0; size];
        let info = reader.next_frame(&mut pixels).map_err(|e| e.to_string())?;
        if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
            return Err(format!(
                "unsupported icon format {:?}/{:?}",
                info.color_type, info.bit_depth
            ));
        }
        pixels.truncate(info.buffer_size());
        Ok(Rgba {
            width: info.width,
            height: info.height,
            pixels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_decodes_to_rgba() {
        let asset = Asset {
            png: include_bytes!("../../../../packaging/icons/tray/color-idle.png"),
            template: false,
        };
        let icon = asset.decode().unwrap();
        assert_eq!((icon.width, icon.height), (32, 32));
        assert_eq!(icon.pixels.len(), 32 * 32 * 4);
    }

    #[test]
    fn garbage_is_an_error() {
        let asset = Asset {
            png: b"not a png",
            template: false,
        };
        assert!(asset.decode().is_err());
    }
}
