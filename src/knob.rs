//! Numbers that can be set when the mod is built, for trying a change against the build without it:
//! `KNOB_WAVE=8 sh build.sh` builds with `knob!("WAVE", 6)` as 8. With nothing set a knob is its default.

/// The number a knob's text says, or the default with no text: digits, with a point and a leading minus if wanted.
pub const fn parse(text: Option<&str>, default: f32) -> f32 {
    let Some(text) = text else { return default };
    let bytes = text.as_bytes();
    let (mut whole, mut part, mut scale, mut point) = (0.0f32, 0.0f32, 1.0f32, false);
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if c == b'.' {
            point = true;
        } else if c >= b'0' && c <= b'9' {
            let digit = (c - b'0') as f32;
            if point {
                scale /= 10.0;
                part += digit * scale;
            } else {
                whole = whole * 10.0 + digit;
            }
        }
        i += 1;
    }
    if !bytes.is_empty() && bytes[0] == b'-' {
        -(whole + part)
    } else {
        whole + part
    }
}

macro_rules! knob {
    ($name:literal, $default:expr) => {
        crate::knob::parse(option_env!(concat!("KNOB_", $name)), $default as f32)
    };
}
pub(crate) use knob;
