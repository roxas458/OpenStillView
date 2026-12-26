pub fn icon_rgba() -> Vec<u8> {
    let mut rgba = Vec::with_capacity(64 * 64 * 4);
    for y in 0i32..64 {
        for x in 0i32..64 {
            let color = if !(4..60).contains(&x) || !(4..60).contains(&y) { [0,0,0,0] }
            else if (10..54).contains(&x) && (14..50).contains(&y) {
                if (x-43)*(x-43)+(y-23)*(y-23) <= 25 { [248,209,111,255] }
                else if y >= 46-(x-24).abs().min(20) || y >= 48-(x-42).abs().min(12) { [68,188,171,255] }
                else { [30,55,78,255] }
            } else { [45,105,159,255] };
            rgba.extend_from_slice(&color);
        }
    }
    rgba
}

