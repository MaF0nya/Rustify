//! Turns the bytes of a picture into pixels of the size in which it is shown.
use crate::draw::{Color, WHITE};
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

/// The colour of the light around a round cover, from its square of pixels: the hue that covers most of the disc, and strong colours count more than pale ones.
/// It is made bright enough for a dark window. A cover without colours has a grey light; without pixels there is none.
pub fn light(pixels: &[u8]) -> Option<Color> {
    const HUES: usize = 24;
    let side = (pixels.len() as f32 / 4.0).sqrt() as usize;
    if side == 0 { return None; }
    let (step, half) = ((side / 64).max(1), side as f32 / 2.0);
    let (mut hues, mut grey, mut seen) = ([[0f32; 4]; HUES], 0.0, 0.0); // red, green and blue, and how much they weigh
    for y in (0..side).step_by(step) { for x in (0..side).step_by(step) {
        if (x as f32 + 0.5 - half).hypot(y as f32 + 0.5 - half) > half { continue; }
        let at = (y * side + x) * 4;
        let [b, g, r] = [0, 1, 2].map(|i| pixels[at + i] as f32);
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let strong = max - min;
        (grey, seen) = (grey + (r + g + b) / 3.0, seen + 1.0);
        if strong < 1.0 { continue; }
        let hue = if max == r { ((g - b) / strong).rem_euclid(6.0) } else if max == g { (b - r) / strong + 2.0 } else { (r - g) / strong + 4.0 };
        let sum = &mut hues[(hue / 6.0 * HUES as f32 + 0.5) as usize % HUES]; // pure red is in the middle of the first one
        for (sum, c) in sum.iter_mut().zip([r, g, b, 1.0]) { *sum += c * strong * strong / max; }
    } }
    // the ones beside a hue help it to win, but do not change its colour
    let near = |n: usize| hues[(n + HUES - 1) % HUES][3] / 2.0 + hues[n][3] + hues[(n + 1) % HUES][3] / 2.0;
    let best = hues[(0..HUES).max_by(|a, b| near(*a).total_cmp(&near(*b)))?];
    let color = if best[3] / seen < 4.0 { [grey / seen; 3] } else { [0, 1, 2].map(|i| best[i] / best[3]) };
    let max = color.iter().fold(1.0, |a: f32, b| a.max(*b));
    let color = if max < 2.0 { [200.0; 3] } else { color.map(|c| c * (200.0 / max).max(1.0)) };
    let shine = 0.299 * color[0] + 0.587 * color[1] + 0.114 * color[2]; // blue looks darker than it is
    Some(Color(color.map(|c| c.round() as u8), 1.0).mix(WHITE, ((55.0 - shine) / (255.0 - shine).max(1.0)).max(0.0)))
}

/// A cover to keep: the middle square of a picture as a JPEG, at most 640 pixels wide.
pub fn cover(bytes: &[u8]) -> Result<Vec<u8>> {
    unsafe {
        let imaging: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = imaging.CreateStream()?;
        stream.InitializeFromMemory(bytes)?;
        let frame = imaging.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        let side = w.min(h).clamp(1, 640);
        let pixels: Vec<u8> = fit(&imaging, &frame.cast()?, None, side, side)?.chunks(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
        let into = windows::Win32::System::Com::StructuredStorage::CreateStreamOnHGlobal(Default::default(), true)?;
        let encoder = imaging.CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null())?;
        encoder.Initialize(&into, WICBitmapEncoderNoCache)?;
        let mut picture = None;
        encoder.CreateNewFrame(&mut picture, std::ptr::null_mut())?;
        let picture = picture.ok_or_else(windows::core::Error::empty)?;
        picture.Initialize(None)?;
        picture.SetSize(side, side)?;
        picture.SetPixelFormat(&mut GUID_WICPixelFormat24bppBGR.clone())?;
        picture.WritePixels(side, side * 3, &pixels)?;
        picture.Commit()?;
        encoder.Commit()?;
        let mut size = 0;
        into.Seek(0, STREAM_SEEK_CUR, Some(&mut size))?;
        into.Seek(0, STREAM_SEEK_SET, None)?;
        let mut file = vec![0; size as usize];
        into.Read(file.as_mut_ptr().cast(), file.len() as u32, None).ok()?;
        Ok(file)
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
    fn the_light_has_the_colour_of_the_cover() {
        // blue, green, red: the upper part of the picture has one colour, the rest another
        let cover = |part: usize, a: [u8; 3], b: [u8; 3]| -> Vec<u8> { (0..100 * 100).flat_map(|n| { let [b, g, r] = if n < part * 100 { a } else { b }; [b, g, r, 255] }).collect() };
        let of = |part, a, b| light(&cover(part, a, b)).unwrap().0;
        let [r, g, b] = of(70, [12, 10, 90], [120, 150, 170]); // dark red with some beige
        assert!(r >= 195 && g < 40 && b < 40, "{r} {g} {b}");
        let [r, g, b] = of(70, [250, 250, 250], [200, 60, 10]); // white with some blue
        assert!(b >= 195 && r < 60 && g < 100, "{r} {g} {b}");
        for grey in [0, 90, 255] { let [r, g, b] = of(50, [grey; 3], [grey; 3]); assert!(r >= 199 && r == g && g == b, "{r} {g} {b}"); }
        assert!(light(&[]).is_none());
    }

    #[test]
    fn fills_the_size_from_the_middle() {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        let file = include_bytes!("../assets/demo.png");
        assert_eq!(cut(file, [36, 292, 53, 53], 53, 53).unwrap()[(5 * 53 + 26) * 4..][..4], [195, 243, 255, 255]); // the cream button: blue, green, red
        assert_eq!(decode(file, 40, 40).unwrap().len(), 6400);
        assert!(decode(b"no picture", 4, 4).is_err());
        let small = cover(file).unwrap();
        assert!(small.starts_with(&[0xff, 0xd8]) && small.len() < file.len() && decode(&small, 40, 40).is_ok() && cover(b"no picture").is_err());
    }
}
