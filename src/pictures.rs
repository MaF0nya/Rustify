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

/// The colour of the light around a round cover, from its square of pixels. A strong hue that covers a good part of the disc gives its colour to the light;
/// a little of it, or a pale one, leaves the light the mean colour of the whole cover, so that a red word on a white cover does not make it red. There is not much between the two: a mixture looks muddy.
/// It is made bright enough for a dark window, but around a dark cover without a clear hue it is only a haze: a bright one would look like a white border. Without pixels there is none.
pub fn light(pixels: &[u8]) -> Option<Color> {
    const HUES: usize = 24;
    let side = (pixels.len() as f32 / 4.0).sqrt() as usize;
    if side == 0 { return None; }
    let (step, half) = ((side / 64).max(1), side as f32 / 2.0);
    let (mut hues, mut all, mut seen, mut bright) = ([[0f32; 5]; HUES], [0f32; 3], 0.0, 0.0); // of a hue: red, green and blue, how much they weigh, and how much of the cover has it
    let rise = |v: f32, from: f32, to: f32| { let t = ((v - from) / (to - from)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) };
    for y in (0..side).step_by(step) { for x in (0..side).step_by(step) {
        if (x as f32 + 0.5 - half).hypot(y as f32 + 0.5 - half) > half { continue; }
        let at = (y * side + x) * 4;
        let [b, g, r] = [0, 1, 2].map(|i| pixels[at + i] as f32);
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let strong = max - min;
        let (lit, dull) = (rise(max, 16.0, 48.0), (r + g + b) / 3.0); // the tint of an almost black pixel is not seen
        for (sum, c) in all.iter_mut().zip([r, g, b]) { *sum += dull + (c - dull) * lit; }
        (seen, bright) = (seen + 1.0, bright + max);
        if strong < 1.0 || lit == 0.0 { continue; }
        let hue = if max == r { ((g - b) / strong).rem_euclid(6.0) } else if max == g { (b - r) / strong + 2.0 } else { (r - g) / strong + 4.0 };
        let sum = &mut hues[(hue / 6.0 * HUES as f32 + 0.5) as usize % HUES]; // pure red is in the middle of the first one
        let weight = strong * strong / max * lit;
        for (sum, v) in sum.iter_mut().zip([r * weight, g * weight, b * weight, weight, max * lit * ((strong / max - 0.2) / 0.3).clamp(0.0, 1.0)]) { *sum += v; }
    } }
    // the ones beside a hue help it to win, but do not change its colour
    let beside = |n: usize| [hues[(n + HUES - 1) % HUES], hues[(n + 1) % HUES]];
    let near = |n: usize| hues[n][3] + beside(n).iter().map(|h| h[3] / 2.0).sum::<f32>();
    let n = (0..HUES).max_by(|a, b| near(*a).total_cmp(&near(*b)))?;
    let grey = all.iter().sum::<f32>() / 3.0;
    let (best, mean) = (hues[n], all.map(|c| (c + grey) / 2.0 / seen)); // a mean colour is only a tint
    let hue = if best[3] > 0.0 { [0, 1, 2].map(|i| best[i] / best[3]) } else { mean };
    let top = |c: [f32; 3]| c[0].max(c[1]).max(c[2]).max(1.0);
    // the colours of skin and wood are only for the light when they are really strong
    let (pale, full) = if n == 1 || n == 2 { (0.5, 0.8) } else { (0.25, 0.55) };
    let part = rise((best[4] + beside(n).iter().map(|h| h[4]).sum::<f32>()) / f32::max(bright, 1.0), 0.1, 0.22) * rise(1.0 - hue[0].min(hue[1]).min(hue[2]) / top(hue), pale, full);
    // both are as bright before they are mixed, else a bright one would hide the other
    let lift = |c: [f32; 3], to: f32| if top(c) < 2.0 { [to; 3] } else { c.map(|v| v * (to / top(c)).max(1.0)) };
    // a deep red stays deep, like wine: as bright as the others it would be the red of a traffic light
    let deep = if n == 0 || n == HUES - 1 { 1.0 - rise(top(hue), 90.0, 180.0) } else { 0.0 };
    let haze = (1.0 - rise(bright / seen, 45.0, 90.0)) * (1.0 - part);
    let (mean, mut hue) = (lift(mean, 180.0 - 88.0 * haze), lift(hue, 200.0 - 70.0 * deep));
    hue[2] = hue[2].max(hue[0] * 0.22 * deep);
    let color: [f32; 3] = std::array::from_fn(|i| mean[i] + (hue[i] - mean[i]) * part);
    let shine = 0.299 * color[0] + 0.587 * color[1] + 0.114 * color[2]; // blue looks darker than it is
    Some(Color(color.map(|c| c.round() as u8), 1.0).mix(WHITE, ((55.0 - shine) / (255.0 - shine).max(1.0)).max(0.0)).fade(1.0 - 0.4 * haze))
}
/// A cover to keep.
pub fn cover(bytes: &[u8]) -> Result<Vec<u8>> { square(bytes, 640) }
/// The middle square of a picture as a JPEG, at most so many pixels wide.
pub fn square(bytes: &[u8], most: u32) -> Result<Vec<u8>> {
    unsafe {
        let imaging: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = imaging.CreateStream()?;
        stream.InitializeFromMemory(bytes)?;
        let frame = imaging.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        let side = w.min(h).clamp(1, most);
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
    fn a_hue_that_no_eye_sees_gives_no_colour() {
        // an almost black cover whose shadows lean to yellow
        let cover: Vec<u8> = (0..100 * 100).flat_map(|n| { let [b, g, r] = if n % 2 == 0 { [5, 7, 7] } else { [2, 3, 3] }; [b, g, r, 255] }).collect();
        let light = light(&cover).unwrap();
        let [r, g, b] = light.0;
        assert!(r.abs_diff(g) < 8 && g.abs_diff(b) < 8 && light.1 < 0.7, "{r} {g} {b} {}", light.1);
    }

    #[test]
    fn the_light_has_the_colour_of_the_cover() {
        // blue, green, red: the upper part of the picture has one colour, the rest another
        let cover = |part: usize, a: [u8; 3], b: [u8; 3]| -> Vec<u8> { (0..100 * 100).flat_map(|n| { let [b, g, r] = if n < part * 100 { a } else { b }; [b, g, r, 255] }).collect() };
        let of = |part, a, b| light(&cover(part, a, b)).unwrap().0;
        let [r, g, b] = of(70, [20, 20, 220], [255, 255, 255]); // bright red
        assert!(r >= 195 && g < 50 && b < 50, "{r} {g} {b}");
        let [r, g, b] = of(70, [12, 10, 90], [120, 150, 170]); // dark red with some beige is like wine
        assert!((110..150).contains(&r) && g < b && b < 50, "{r} {g} {b}");
        let [r, g, b] = of(30, [250, 250, 250], [200, 60, 10]); // mostly blue
        assert!(b >= 180 && r < 90 && g < 120, "{r} {g} {b}");
        let [r, g, b] = of(88, [240, 240, 240], [20, 20, 230]); // a red word on white does not make the light red
        assert!(r >= 200 && g >= 180 && b >= 180, "{r} {g} {b}");
        let [r, g, b] = of(55, [110, 134, 206], [30, 30, 30]); // pale skin in the dark stays pale
        assert!(r >= 170 && r - b < 50 && g > b, "{r} {g} {b}");
        let haze = light(&cover(12, [225, 230, 235], [22, 20, 26])).unwrap(); // black with white letters: a haze, no white border
        assert!(haze.0.iter().all(|c| (80..110).contains(c)) && haze.1 < 0.65, "{haze:?}");
        let blue = light(&cover(60, [90, 40, 12], [10, 10, 10])).unwrap(); // dark, but clearly blue: as bright as ever
        assert!(blue.0[2] >= 180 && blue.1 > 0.95, "{blue:?}");
        let [r, g, b] = of(22, [40, 30, 225], [120, 125, 125]); // a fifth is red, the rest is grey: a clean red, not a muddy pink
        assert!(r >= 190 && g < 80 && b < 90, "{r} {g} {b}");
        for grey in [90, 255] { let [r, g, b] = of(50, [grey; 3], [grey; 3]); assert!(r >= 179 && r == g && g == b, "{r} {g} {b}"); }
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
