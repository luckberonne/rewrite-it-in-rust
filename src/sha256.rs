//! SHA-256, to tell whether a file is still the one a recording was made with.
//!
//! The hashes of the standard library may change with the compiler, and these end up in files that
//! people commit. With this one, `sha256sum` answers the same.

use std::io::{self, Write};

const START: [u32; 8] = [
    0x6a09_e667,
    0xbb67_ae85,
    0x3c6e_f372,
    0xa54f_f53a,
    0x510e_527f,
    0x9b05_688c,
    0x1f83_d9ab,
    0x5be0_cd19,
];

const ROUND: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

pub(crate) struct Sha256 {
    state: [u32; 8],
    /// The bytes that don't fill a block yet.
    block: Vec<u8>,
    bytes: u64,
}

impl Sha256 {
    pub(crate) fn new() -> Self {
        Sha256 {
            state: START,
            block: Vec::with_capacity(64),
            bytes: 0,
        }
    }

    /// The hash of everything written so far, in hexadecimal.
    pub(crate) fn hex(mut self) -> String {
        let bits = self.bytes.wrapping_mul(8);
        self.block.push(0x80);
        // The length goes in the last 8 bytes of a block.
        let end = if self.block.len() > 56 { 128 } else { 64 };
        self.block.resize(end - 8, 0);
        self.block.extend(bits.to_be_bytes());
        let last = std::mem::take(&mut self.block);
        for block in last.chunks_exact(64) {
            self.compress(block);
        }
        self.state
            .iter()
            .map(|word| format!("{word:08x}"))
            .collect()
    }

    fn compress(&mut self, block: &[u8]) {
        let mut w = [0u32; 64];
        for (word, b) in w.iter_mut().zip(block.chunks_exact(4)) {
            *word = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
        }
        for i in 16..64 {
            let (x, y) = (w[i - 15], w[i - 2]);
            let a = x.rotate_right(7) ^ x.rotate_right(18) ^ (x >> 3);
            let b = y.rotate_right(17) ^ y.rotate_right(19) ^ (y >> 10);
            w[i] = add(&[w[i - 16], a, w[i - 7], b]);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for (k, w) in ROUND.iter().zip(w) {
            let mix_e = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let mix_a = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let x = add(&[h, mix_e, (e & f) ^ (!e & g), *k, w]);
            let y = add(&[mix_a, (a & b) ^ (a & c) ^ (b & c)]);
            (h, g, f, e) = (g, f, e, d.wrapping_add(x));
            (d, c, b, a) = (c, b, a, x.wrapping_add(y));
        }
        for (word, more) in self.state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *word = word.wrapping_add(more);
        }
    }
}

fn add(words: &[u32]) -> u32 {
    words.iter().fold(0, |sum, word| sum.wrapping_add(*word))
}

impl Write for Sha256 {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.bytes += bytes.len() as u64;
        let mut rest = bytes;
        while self.block.len() + rest.len() >= 64 {
            let (now, later) = rest.split_at(64 - self.block.len());
            let mut block = std::mem::take(&mut self.block);
            block.extend_from_slice(now);
            self.compress(&block);
            block.clear();
            self.block = block;
            rest = later;
        }
        self.block.extend_from_slice(rest);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(crate) fn sha256(bytes: &[u8]) -> String {
    let mut hash = Sha256::new();
    // Writing to memory does not fail.
    let _ = hash.write_all(bytes);
    hash.hex()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gives_the_published_hashes() {
        for (text, hash) in [
            (
                "",
                "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            ),
            (
                "abc",
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            ),
            (
                "abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
                "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1",
            ),
        ] {
            assert_eq!(sha256(text.as_bytes()), hash);
        }
        let million = vec![b'a'; 1_000_000];
        assert_eq!(
            sha256(&million),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }

    #[test]
    fn how_the_bytes_arrive_does_not_matter() {
        let bytes: Vec<u8> = (0..=255).cycle().take(300).collect();
        for step in [1, 3, 55, 63, 64, 65, 200] {
            let mut hash = Sha256::new();
            for part in bytes.chunks(step) {
                hash.write_all(part).unwrap();
            }
            assert_eq!(hash.hex(), sha256(&bytes), "{step}");
        }
    }
}
