//! Hand-tuned GIF LZW encoder.
//!
//! This is a straight LZW implementation with an open-addressing dictionary
//! table.  It produces the same decoded pixels as `weezl` (the reference
//! encoder used before revision 11) but is measurably faster and never needs
//! a tree of code nodes.  The emitted bytes are allowed to differ; GIF only
//! specifies the decoder.

const EMPTY: u32 = u32::MAX;
const HASH_BITS: usize = 13;
const HASH_SIZE: usize = 1 << HASH_BITS;
const HASH_MASK: usize = HASH_SIZE - 1;
const MAX_CODE: u16 = 4095;

pub struct LzwEncoder {
    keys: Vec<u32>,
    vals: Vec<u16>,
    acc: u32,
    nbits: u32,
}

impl Default for LzwEncoder {
    fn default() -> Self {
        Self::new()
    }
}

impl LzwEncoder {
    pub fn new() -> Self {
        Self {
            keys: vec![EMPTY; HASH_SIZE],
            vals: vec![0; HASH_SIZE],
            acc: 0,
            nbits: 0,
        }
    }

    #[inline(always)]
    fn put(out: &mut Vec<u8>, acc: &mut u32, nbits: &mut u32, code: u16, width: u32) {
        *acc |= (code as u32) << *nbits;
        *nbits += width;
        while *nbits >= 8 {
            out.push(*acc as u8);
            *acc >>= 8;
            *nbits -= 8;
        }
    }

    /// Append the raw LZW code stream (no GIF sub-block framing) to `out`.
    /// `data` indices must be below `1 << min_code`; unchanged pixels use
    /// the encoder's transparent index supplied by `localize`.
    pub fn encode_into(&mut self, data: &[u8], min_code: u8, out: &mut Vec<u8>) {
        out.clear();
        self.acc = 0;
        self.nbits = 0;
        self.keys.fill(EMPTY);

        let clear = 1u16 << min_code;
        let end = clear + 1;
        let mut width = min_code as u32 + 1;
        let mut next = end + 1;

        Self::put(out, &mut self.acc, &mut self.nbits, clear, width);
        if data.is_empty() {
            Self::put(out, &mut self.acc, &mut self.nbits, end, width);
            if self.nbits > 0 {
                out.push(self.acc as u8);
            }
            return;
        }

        let mut prefix = data[0] as u16;
        for &b in &data[1..] {
            let key = ((prefix as u32) << 8) | b as u32;
            let mut slot = (key.wrapping_mul(0x9E37_79B1) >> 19) as usize & HASH_MASK;
            let mut found = None;
            loop {
                let k = self.keys[slot];
                if k == key {
                    found = Some(self.vals[slot]);
                    break;
                }
                if k == EMPTY {
                    break;
                }
                slot = (slot + 1) & HASH_MASK;
            }
            if let Some(code) = found {
                prefix = code;
                continue;
            }

            Self::put(out, &mut self.acc, &mut self.nbits, prefix, width);
            if next < MAX_CODE {
                self.keys[slot] = key;
                self.vals[slot] = next;
                next += 1;
                // The decoder inserts one code later than the encoder, so the
                // width increase is delayed by one emitted code.
                if next > (1 << width) && width < 12 {
                    width += 1;
                }
            } else {
                Self::put(out, &mut self.acc, &mut self.nbits, clear, width);
                self.keys.fill(EMPTY);
                next = end + 1;
                width = min_code as u32 + 1;
            }
            prefix = b as u16;
        }

        Self::put(out, &mut self.acc, &mut self.nbits, prefix, width);
        // Reading the final prefix makes the decoder add one more entry, which
        // can widen the code before it reads the end marker.
        if next >= (1 << width) - 1 && width < 12 {
            width += 1;
        }
        Self::put(out, &mut self.acc, &mut self.nbits, end, width);
        if self.nbits > 0 {
            out.push(self.acc as u8);
        }
    }
}

/// Encode a stream with a fresh scratch table.
#[cfg(test)]
pub fn encode(data: &[u8], min_code: u8) -> Vec<u8> {
    let mut enc = LzwEncoder::new();
    let mut out = Vec::new();
    enc.encode_into(data, min_code, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use weezl::{decode::Decoder, BitOrder};

    fn roundtrip(data: &[u8], min_code: u8) {
        let packed = encode(data, min_code);
        let decoded = Decoder::new(BitOrder::Lsb, min_code)
            .decode(&packed)
            .expect("decode");
        assert_eq!(&decoded, data, "min_code={min_code} len={}", data.len());
    }

    #[test]
    fn roundtrips_short_and_long_streams() {
        for min_code in [2u8, 4, 8] {
            let limit = 1u16 << min_code;
            for len in [0usize, 1, 2, 3, 17, 255, 4096, 100_000] {
                let mut state = 0x1234_5678u32;
                let data: Vec<u8> = (0..len)
                    .map(|_| {
                        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                        ((state >> 8) % limit as u32) as u8
                    })
                    .collect();
                roundtrip(&data, min_code);
            }
        }
    }

    #[test]
    fn roundtrips_runs_and_dictionary_clears() {
        let mut data = Vec::new();
        for i in 0..300_000usize {
            data.push(if (i / 997) % 2 == 0 {
                255
            } else {
                (i % 251) as u8
            });
        }
        roundtrip(&data, 8);
    }
}
