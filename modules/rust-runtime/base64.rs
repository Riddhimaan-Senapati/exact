pub(super) const BASE64: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// The six bits of each base64 character, and 64 for every other byte.
const SIX_BITS: [u8; 256] = {
    let mut table = [64; 256];
    let mut index = 0;
    while index < 64 {
        table[BASE64[index as usize] as usize] = index;
        index += 1;
    }
    table
};

fn quantum(digits: [u8; 4]) -> Option<[u8; 3]> {
    let [a, b, c, d] = digits.map(|ch| SIX_BITS[usize::from(ch)]);
    ((a | b | c | d) < 64).then_some([(a << 2) | (b >> 4), (b << 4) | (c >> 2), (c << 6) | d])
}

/// Read an app-local module's JSON bytes. The door checks the size before
/// scanning the digits. The provider decodes with the same padding rules.
pub struct Base64Input<'a>(&'a [u8]);

impl<'a> Base64Input<'a> {
    /// Check the encoded length and set aside up to two pad characters.
    pub fn padded(text: &'a str) -> Option<Self> {
        if !text.len().is_multiple_of(4) {
            return None;
        }
        let data = text.strip_suffix("==").or_else(|| text.strip_suffix('='));
        Some(Self(data.unwrap_or(text).as_bytes()))
    }

    /// The exact number of bytes if decoding succeeds.
    pub fn decoded_len(&self) -> usize {
        self.0.len() - self.0.len().div_ceil(4)
    }

    /// Validate and decode. Discard any bytes written if this returns `None`.
    pub fn decode(self, mut write: impl FnMut(&[u8])) -> Option<()> {
        let (whole, tail) = self.0.as_chunks();
        for &digits in whole {
            write(&quantum(digits)?);
        }
        if !tail.is_empty() {
            let mut digits = [b'A'; 4];
            digits[..tail.len()].copy_from_slice(tail);
            let block = quantum(digits)?;
            let (data, pad) = block.split_at(tail.len() - 1);
            if pad.iter().any(|&byte| byte != 0) {
                return None;
            }
            write(data);
        }
        Some(())
    }
}
