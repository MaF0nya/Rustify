//! Turns the bytes of a picture into pixels of the size in which it is shown.
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::core::{Interface, Result};

/// The middle of the picture, scaled so that it fills `width` × `height`; four bytes a pixel.
pub fn decode(bytes: &[u8], width: u32, height: u32) -> Result<Vec<u8>> {
    unsafe {
        let imaging: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = imaging.CreateStream()?;
        stream.InitializeFromMemory(bytes)?;
        let frame = imaging.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        fit(&imaging, &frame.cast()?, None, width, height)
    }
}

/// A piece of a picture file (`x,y,w,h`), for the demonstration.
pub fn cut(file: &[u8], piece: [i32; 4], width: u32, height: u32) -> Result<Vec<u8>> {
    unsafe {
        let imaging: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = imaging.CreateStream()?;
        stream.InitializeFromMemory(file)?;
        let frame = imaging.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        fit(&imaging, &frame.cast()?, Some(piece), width, height)
    }
}

unsafe fn fit(imaging: &IWICImagingFactory, source: &IWICBitmapSource, piece: Option<[i32; 4]>, width: u32, height: u32) -> Result<Vec<u8>> {
    unsafe {
        let (mut w, mut h) = (0, 0);
        source.GetSize(&mut w, &mut h)?;
        let [x, y, pw, ph] = piece.unwrap_or_else(|| {
            let zoom = (w as f64 / width as f64).min(h as f64 / height as f64);
            let (pw, ph) = (((width as f64 * zoom).round() as i32).clamp(1, w as i32), ((height as f64 * zoom).round() as i32).clamp(1, h as i32));
            [(w as i32 - pw) / 2, (h as i32 - ph) / 2, pw, ph]
        });
        let clipper = imaging.CreateBitmapClipper()?;
        clipper.Initialize(source, &WICRect { X: x, Y: y, Width: pw, Height: ph })?;
        let scaler = imaging.CreateBitmapScaler()?;
        scaler.Initialize(&clipper, width, height, WICBitmapInterpolationModeFant)?;
        let pixels = WICConvertBitmapSource(&GUID_WICPixelFormat32bppPBGRA, &scaler)?;
        let mut bytes = vec![0; (width * height * 4) as usize];
        pixels.CopyPixels(std::ptr::null(), width * 4, &mut bytes)?;
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_the_size_from_the_middle() {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        let file = include_bytes!("../assets/demo.png");
        assert_eq!(cut(file, [36, 292, 53, 53], 53, 53).unwrap()[(5 * 53 + 26) * 4..][..4], [195, 243, 255, 255]); // the cream button: blue, green, red
        assert_eq!(decode(file, 40, 40).unwrap().len(), 6400);
        assert!(decode(b"no picture", 4, 4).is_err());
    }
}
