use formremote_proto::limits;

use crate::Picture;

/// The size in which a screen of this size is sent: its own, or the largest of
/// the same shape that a viewer takes.
pub fn sent_size(width: u32, height: u32) -> (u32, u32) {
    if limits::fits_picture(width, height) || width == 0 || height == 0 {
        return (width, height);
    }
    let (wide, high) = (f64::from(width), f64::from(height));
    let side = f64::from(limits::PICTURE_SIDE);
    let by = (side / wide).min(side / high).min((limits::PICTURE_PIXELS as f64 / wide / high).sqrt());
    let part = |whole: f64| ((whole * by) as u32).clamp(1, limits::PICTURE_SIDE);
    (part(wide), part(high))
}

/// Makes a picture that is larger than a viewer takes smaller. Each new pixel
/// is the mean of the ones it stands for, so thin lines fade and do not vanish.
pub fn shrink(picture: &mut Picture) {
    let (width, height) = sent_size(picture.width, picture.height);
    if (width, height) == (picture.width, picture.height) {
        return;
    }
    let spans = |whole: u32, parts: u32| -> Vec<(usize, usize)> {
        let at = |part: u32| (u64::from(part) * u64::from(whole) / u64::from(parts)) as usize;
        (0..parts).map(|part| (at(part), at(part + 1))).collect()
    };
    let columns = spans(picture.width, width);
    let stride = picture.stride();
    let mut pixels = Vec::with_capacity(width as usize * height as usize * Picture::BYTES);
    let mut sums = vec![[0u32; 3]; width as usize];
    for (top, bottom) in spans(picture.height, height) {
        sums.fill([0; 3]);
        for row in picture.pixels[top * stride..bottom * stride].chunks_exact(stride) {
            for (sum, (left, right)) in sums.iter_mut().zip(&columns) {
                for pixel in row[left * Picture::BYTES..right * Picture::BYTES].chunks_exact(Picture::BYTES) {
                    for (whole, value) in sum.iter_mut().zip(pixel) {
                        *whole += u32::from(*value);
                    }
                }
            }
        }
        for (sum, (left, right)) in sums.iter().zip(&columns) {
            let count = ((bottom - top) * (right - left)) as u32;
            pixels.extend(sum.map(|whole| (whole / count) as u8));
            pixels.push(0);
        }
    }
    *picture = Picture { width, height, pixels };
}
