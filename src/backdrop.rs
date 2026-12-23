//! The living background behind the lyrics: four discs of the blurred cover that turn over each other, as in Beautiful Lyrics.
//! All four show the same small picture, and Windows itself turns them: this program does nothing while they move.
use crate::motion::{ease, fade, now};
use crate::sky_layer::put;
use crate::window::new_surface;
use std::time::Instant;
use windows::Win32::Graphics::DirectComposition::*;
use windows::core::{Interface, Result};

pub const SIDE: u32 = 96; // pixels of the picture
const HALF: f32 = SIDE as f32 / 2.0;
const SOLID: f32 = 0.6; // up to this part of its radius a disc covers what is below, then it fades

/// Where a disc stands in the window (0 to 1), its radius in halves of the window's diagonal, degrees in a second, and how much it covers.
const DISCS: [((f32, f32), f32, f32, f32); 4] = [((0.5, 0.5), 1.05 / SOLID, -5.0, 1.0), ((0.5, 0.5), 0.9, 9.0, 0.75), ((0.12, 0.25), 0.75, 14.0, 0.6), ((0.9, 0.8), 0.8, -11.0, 0.6)];

pub struct Backdrop { pub root: IDCompositionVisual2, group: Option<IDCompositionVisual2>, discs: Vec<IDCompositionVisual2>, shown: Option<(String, (i32, i32))>, since: Instant, gone: Vec<(IDCompositionVisual2, f64)> }

const CHANGE: f32 = 0.9; // seconds from one picture to the next

impl Backdrop {
    pub fn create(composition: &IDCompositionDesktopDevice) -> Result<Backdrop> {
        Ok(Backdrop { root: unsafe { composition.CreateVisual()? }, group: None, discs: vec![], shown: None, since: Instant::now(), gone: vec![] })
    }

    pub fn shows(&self, picture: &str, size: (i32, i32)) -> bool { self.shown.as_ref().is_some_and(|s| s.0 == picture && s.1 == size) }

    pub fn shows_picture(&self, picture: &str) -> bool { self.shown.as_ref().is_some_and(|s| s.0 == picture) }

    pub fn hide(&mut self, composition: &IDCompositionDesktopDevice) -> Result<()> {
        self.shown = None;
        let Some(group) = self.group.take() else { return Ok(()) };
        fade(&group, &ease(composition, 1.0, 0.0, 0.35, 0.3)?)?;
        self.gone.push((group, now() + 0.35));
        Ok(())
    }

    pub fn sweep(&mut self) -> Result<bool> {
        for (group, _) in self.gone.extract_if(.., |g| g.1 <= now()) { unsafe { self.root.RemoveVisual(&group)?; } }
        Ok(!self.gone.is_empty())
    }

    /// Shows a picture of `SIDE` × `SIDE` pixels, or with `None` fits the present one to another size of the window.
    pub fn show(&mut self, composition: &IDCompositionDesktopDevice, picture: &str, pixels: Option<&[u8]>, size: (i32, i32)) -> Result<()> {
        let surface = match pixels {
            Some(pixels) => { let surface = new_surface(composition, SIDE as i32, SIDE as i32)?; put(&surface, SIDE as i32, SIDE as i32, &soften(pixels))?; Some(surface) }
            None => None,
        };
        if surface.is_some() {
            // the new picture comes over the old one, which stays below until it is covered
            let group = unsafe { composition.CreateVisual()? };
            self.discs.clear();
            for _ in DISCS { unsafe { let disc = composition.CreateVisual()?; group.AddVisual(&disc, false, None)?; self.discs.push(disc); } }
            unsafe { self.root.AddVisual(&group, false, None)?; }
            let first = self.group.is_none();
            fade(&group, &ease(composition, 0.0, 1.0, if first { 0.4 } else { CHANGE }, 0.0)?)?;
            if let Some(old) = self.group.replace(group) { self.gone.push((old, now() + CHANGE as f64)); }
        }
        let (w, h) = (size.0 as f32, size.1 as f32);
        for (disc, ((x, y), radius, speed, light)) in self.discs.iter().zip(DISCS) {
            let radius = radius * w.hypot(h) / 2.0;
            unsafe {
                if let Some(surface) = &surface { disc.SetContent(surface)?; }
                disc.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)?;
                disc.cast::<IDCompositionVisual3>()?.SetOpacity2(light)?;
                let turn = composition.CreateRotateTransform()?;
                turn.SetCenterX2(HALF)?;
                turn.SetCenterY2(HALF)?;
                let angle = composition.CreateAnimation()?;
                angle.AddCubic(0.0, (self.since.elapsed().as_secs_f32() * speed) % 360.0, speed, 0.0, 0.0)?;
                turn.SetAngle(&angle)?;
                let zoom = composition.CreateScaleTransform()?;
                zoom.SetScaleX2(radius / HALF)?;
                zoom.SetScaleY2(radius / HALF)?;
                disc.SetTransform(&composition.CreateTransformGroup(&[Some(turn.cast()?), Some(zoom.cast()?)])?)?;
                disc.SetOffsetX2(w * x - radius)?;
                disc.SetOffsetY2(h * y - radius)?;
            }
        }
        self.shown = Some((picture.into(), size));
        Ok(())
    }
}

/// The cover as a soft disc: blurred, with stronger colours, and dark enough for white words.
fn soften(pixels: &[u8]) -> Vec<u8> {
    let side = SIDE as usize;
    let mut now: Vec<[f32; 3]> = pixels.chunks_exact(4).map(|p| [p[0] as f32, p[1] as f32, p[2] as f32]).collect();
    // three passes of a running mean are almost a gaussian blur
    let reach = 7i32;
    for _ in 0..3 {
        for across in [true, false] {
            let old = now.clone();
            for y in 0..side { for x in 0..side {
                let mut sum = [0.0; 3];
                for step in -reach..=reach {
                    let (sx, sy) = if across { (x as i32 + step, y as i32) } else { (x as i32, y as i32 + step) };
                    let from = old[sy.clamp(0, side as i32 - 1) as usize * side + sx.clamp(0, side as i32 - 1) as usize];
                    for i in 0..3 { sum[i] += from[i]; }
                }
                now[y * side + x] = sum.map(|s| s / (2 * reach + 1) as f32);
            } }
        }
    }
    let light = |p: &[f32; 3]| 0.114 * p[0] + 0.587 * p[1] + 0.299 * p[2];
    let mean = now.iter().map(light).sum::<f32>() / now.len() as f32;
    let dim = (62.0 / mean.max(1.0)).min(0.75);
    now.iter().enumerate().flat_map(|(n, p)| {
        let grey = light(p);
        let away = ((n % side) as f32 + 0.5 - HALF).hypot((n / side) as f32 + 0.5 - HALF) / HALF;
        let cover = ((1.0 - away) / (1.0 - SOLID)).clamp(0.0, 1.0);
        let cover = cover * cover * (3.0 - 2.0 * cover);
        let color = p.map(|c| ((grey + (c - grey) * 1.7) * dim).clamp(0.0, 255.0));
        [color[0] * cover, color[1] * cover, color[2] * cover, 255.0 * cover].map(|c| c.round() as u8)
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_white_cover_becomes_dark_and_its_corners_clear() {
        let disc = soften(&vec![255; (SIDE * SIDE * 4) as usize]);
        let at = |x: usize, y: usize| disc[(y * SIDE as usize + x) * 4..][..4].to_vec();
        assert_eq!((at(48, 48), at(0, 0)), (vec![62, 62, 62, 255], vec![0; 4]));
    }
}
