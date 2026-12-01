//! The ciphers and hashes that encrypted PDF files use: RC4 and AES
//! (in CBC mode), MD5 and the SHA-2 family. Nothing here knows about
//! PDF.
//!
//! These are the published algorithms, written out plainly. They are
//! used to read a file that its owner chose to lock, not to keep
//! anything secret: no care is taken to run in constant time.

/// MD5 of some bytes.
pub(crate) fn md5(data: &[u8]) -> [u8; 16] {
    const SHIFTS: [u32; 16] = [7, 12, 17, 22, 5, 9, 14, 20, 4, 11, 16, 23, 6, 10, 15, 21];
    #[rustfmt::skip]
    const K: [u32; 64] = [
    0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a,
    0xa8304613, 0xfd469501, 0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be,
    0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340,
    0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
    0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed, 0xa9e3e905, 0xfcefa3f8,
    0x676f02d9, 0x8d2a4c8a, 0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c,
    0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa,
    0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
    0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92,
    0xffeff47d, 0x85845dd1, 0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1,
    0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
    ];
    let mut state: [u32; 4] = [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476];
    for block in padded(data, 64, false).as_chunks::<64>().0 {
        let words: [u32; 16] =
            std::array::from_fn(|i| u32::from_le_bytes([0, 1, 2, 3].map(|b| block[i * 4 + b])));
        let [mut a, mut b, mut c, mut d] = state;
        for i in 0..64 {
            let (mix, word) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let sum = a.wrapping_add(mix).wrapping_add(K[i]).wrapping_add(words[word]);
            (a, d, c) = (d, c, b);
            b = b.wrapping_add(sum.rotate_left(SHIFTS[i / 16 * 4 + i % 4]));
        }
        for (state, value) in state.iter_mut().zip([a, b, c, d]) {
            *state = state.wrapping_add(value);
        }
    }
    let mut out = [0; 16];
    for (bytes, word) in out.as_chunks_mut::<4>().0.iter_mut().zip(state) {
        *bytes = word.to_le_bytes();
    }
    out
}

/// The message with the padding of MD5 and SHA: a 1 bit, zeros, and the
/// length in bits, to a whole number of blocks.
fn padded(data: &[u8], block: usize, big_endian: bool) -> Vec<u8> {
    let length = block / 8;
    let mut out = data.to_vec();
    out.push(0x80);
    while out.len() % block != block - length {
        out.push(0);
    }
    let bits = (data.len() as u128) * 8;
    if big_endian {
        out.extend(&bits.to_be_bytes()[16 - length..]);
    } else {
        out.extend(&bits.to_le_bytes()[..length]);
    }
    out
}

/// SHA-256 of some bytes.
pub(crate) fn sha256(data: &[u8]) -> [u8; 32] {
    #[rustfmt::skip]
    const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1,
    0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3,
    0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
    0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147,
    0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
    0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
    0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
    0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208,
    0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    #[rustfmt::skip]
    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    for block in padded(data, 64, true).as_chunks::<64>().0 {
        let mut words = [0u32; 64];
        for (i, bytes) in block.as_chunks::<4>().0.iter().enumerate() {
            words[i] = u32::from_be_bytes(*bytes);
        }
        for i in 16..64 {
            let (early, late) = (words[i - 15], words[i - 2]);
            let s0 = early.rotate_right(7) ^ early.rotate_right(18) ^ (early >> 3);
            let s1 = late.rotate_right(17) ^ late.rotate_right(19) ^ (late >> 10);
            words[i] = words[i - 16].wrapping_add(s0).wrapping_add(words[i - 7]).wrapping_add(s1);
        }
        let mut v = state;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let choice = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let first = v[7].wrapping_add(s1).wrapping_add(choice).wrapping_add(K[i]).wrapping_add(words[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let majority = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let second = s0.wrapping_add(majority);
            v = [first.wrapping_add(second), v[0], v[1], v[2], v[3].wrapping_add(first), v[4], v[5], v[6]];
        }
        for (state, value) in state.iter_mut().zip(v) {
            *state = state.wrapping_add(value);
        }
    }
    let mut out = [0; 32];
    for (bytes, word) in out.as_chunks_mut::<4>().0.iter_mut().zip(state) {
        *bytes = word.to_be_bytes();
    }
    out
}

/// SHA-512 of some bytes, or SHA-384 (which is SHA-512 from another
/// start, cut to 48 bytes).
fn sha512_from(data: &[u8], mut state: [u64; 8]) -> [u8; 64] {
    #[rustfmt::skip]
    const K: [u64; 80] = [
    0x428a2f98d728ae22, 0x7137449123ef65cd, 0xb5c0fbcfec4d3b2f, 0xe9b5dba58189dbbc,
    0x3956c25bf348b538, 0x59f111f1b605d019, 0x923f82a4af194f9b, 0xab1c5ed5da6d8118,
    0xd807aa98a3030242, 0x12835b0145706fbe, 0x243185be4ee4b28c, 0x550c7dc3d5ffb4e2,
    0x72be5d74f27b896f, 0x80deb1fe3b1696b1, 0x9bdc06a725c71235, 0xc19bf174cf692694,
    0xe49b69c19ef14ad2, 0xefbe4786384f25e3, 0x0fc19dc68b8cd5b5, 0x240ca1cc77ac9c65,
    0x2de92c6f592b0275, 0x4a7484aa6ea6e483, 0x5cb0a9dcbd41fbd4, 0x76f988da831153b5,
    0x983e5152ee66dfab, 0xa831c66d2db43210, 0xb00327c898fb213f, 0xbf597fc7beef0ee4,
    0xc6e00bf33da88fc2, 0xd5a79147930aa725, 0x06ca6351e003826f, 0x142929670a0e6e70,
    0x27b70a8546d22ffc, 0x2e1b21385c26c926, 0x4d2c6dfc5ac42aed, 0x53380d139d95b3df,
    0x650a73548baf63de, 0x766a0abb3c77b2a8, 0x81c2c92e47edaee6, 0x92722c851482353b,
    0xa2bfe8a14cf10364, 0xa81a664bbc423001, 0xc24b8b70d0f89791, 0xc76c51a30654be30,
    0xd192e819d6ef5218, 0xd69906245565a910, 0xf40e35855771202a, 0x106aa07032bbd1b8,
    0x19a4c116b8d2d0c8, 0x1e376c085141ab53, 0x2748774cdf8eeb99, 0x34b0bcb5e19b48a8,
    0x391c0cb3c5c95a63, 0x4ed8aa4ae3418acb, 0x5b9cca4f7763e373, 0x682e6ff3d6b2b8a3,
    0x748f82ee5defb2fc, 0x78a5636f43172f60, 0x84c87814a1f0ab72, 0x8cc702081a6439ec,
    0x90befffa23631e28, 0xa4506cebde82bde9, 0xbef9a3f7b2c67915, 0xc67178f2e372532b,
    0xca273eceea26619c, 0xd186b8c721c0c207, 0xeada7dd6cde0eb1e, 0xf57d4f7fee6ed178,
    0x06f067aa72176fba, 0x0a637dc5a2c898a6, 0x113f9804bef90dae, 0x1b710b35131c471b,
    0x28db77f523047d84, 0x32caab7b40c72493, 0x3c9ebe0a15c9bebc, 0x431d67c49c100d4c,
    0x4cc5d4becb3e42b6, 0x597f299cfc657e2a, 0x5fcb6fab3ad6faec, 0x6c44198c4a475817,
    ];
    for block in padded(data, 128, true).as_chunks::<128>().0 {
        let mut words = [0u64; 80];
        for (i, bytes) in block.as_chunks::<8>().0.iter().enumerate() {
            words[i] = u64::from_be_bytes(*bytes);
        }
        for i in 16..80 {
            let (early, late) = (words[i - 15], words[i - 2]);
            let s0 = early.rotate_right(1) ^ early.rotate_right(8) ^ (early >> 7);
            let s1 = late.rotate_right(19) ^ late.rotate_right(61) ^ (late >> 6);
            words[i] = words[i - 16].wrapping_add(s0).wrapping_add(words[i - 7]).wrapping_add(s1);
        }
        let mut v = state;
        for i in 0..80 {
            let s1 = v[4].rotate_right(14) ^ v[4].rotate_right(18) ^ v[4].rotate_right(41);
            let choice = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let first = v[7].wrapping_add(s1).wrapping_add(choice).wrapping_add(K[i]).wrapping_add(words[i]);
            let s0 = v[0].rotate_right(28) ^ v[0].rotate_right(34) ^ v[0].rotate_right(39);
            let majority = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let second = s0.wrapping_add(majority);
            v = [first.wrapping_add(second), v[0], v[1], v[2], v[3].wrapping_add(first), v[4], v[5], v[6]];
        }
        for (state, value) in state.iter_mut().zip(v) {
            *state = state.wrapping_add(value);
        }
    }
    let mut out = [0; 64];
    for (bytes, word) in out.as_chunks_mut::<8>().0.iter_mut().zip(state) {
        *bytes = word.to_be_bytes();
    }
    out
}

pub(crate) fn sha512(data: &[u8]) -> [u8; 64] {
    #[rustfmt::skip]
    const START: [u64; 8] = [
        0x6a09e667f3bcc908, 0xbb67ae8584caa73b, 0x3c6ef372fe94f82b, 0xa54ff53a5f1d36f1,
        0x510e527fade682d1, 0x9b05688c2b3e6c1f, 0x1f83d9abfb41bd6b, 0x5be0cd19137e2179,
    ];
    sha512_from(data, START)
}

pub(crate) fn sha384(data: &[u8]) -> [u8; 48] {
    #[rustfmt::skip]
    const START: [u64; 8] = [
        0xcbbb9d5dc1059ed8, 0x629a292a367cd507, 0x9159015a3070dd17, 0x152fecd8f70e5939,
        0x67332667ffc00b31, 0x8eb44a8768581511, 0xdb0c2e0d64f98fa7, 0x47b5481dbefa4fa4,
    ];
    let whole = sha512_from(data, START);
    std::array::from_fn(|i| whole[i])
}

/// RC4: the same call encrypts and decrypts.
pub(crate) fn rc4(key: &[u8], data: &[u8]) -> Vec<u8> {
    if key.is_empty() {
        return data.to_vec();
    }
    let mut state: [u8; 256] = std::array::from_fn(|i| i as u8);
    let mut j = 0u8;
    for i in 0..256 {
        j = j.wrapping_add(state[i]).wrapping_add(key[i % key.len()]);
        state.swap(i, usize::from(j));
    }
    let (mut i, mut j) = (0u8, 0u8);
    data.iter()
        .map(|&byte| {
            i = i.wrapping_add(1);
            j = j.wrapping_add(state[usize::from(i)]);
            state.swap(usize::from(i), usize::from(j));
            byte ^ state[usize::from(state[usize::from(i)].wrapping_add(state[usize::from(j)]))]
        })
        .collect()
}

/// Multiply by x in the field of AES.
const fn times_x(value: u8) -> u8 {
    (value << 1) ^ if value & 0x80 != 0 { 0x1b } else { 0 }
}

/// Multiply two elements of the field of AES.
const fn times(mut a: u8, mut b: u8) -> u8 {
    let mut product = 0;
    while b != 0 {
        if b & 1 != 0 {
            product ^= a;
        }
        a = times_x(a);
        b >>= 1;
    }
    product
}

/// The substitution box of AES, and its inverse.
const SBOX: [u8; 256] = {
    let mut sbox = [0u8; 256];
    // p goes through all elements but zero (it is multiplied by 3),
    // and q through their inverses (it is divided by 3).
    let (mut p, mut q) = (1u8, 1u8);
    loop {
        p = p ^ times_x(p);
        q ^= q << 1;
        q ^= q << 2;
        q ^= q << 4;
        if q & 0x80 != 0 {
            q ^= 0x09;
        }
        sbox[p as usize] =
            q ^ q.rotate_left(1) ^ q.rotate_left(2) ^ q.rotate_left(3) ^ q.rotate_left(4) ^ 0x63;
        if p == 1 {
            break;
        }
    }
    sbox[0] = 0x63;
    sbox
};
const INVERSE_SBOX: [u8; 256] = {
    let mut inverse = [0u8; 256];
    let mut i = 0;
    while i < 256 {
        inverse[SBOX[i] as usize] = i as u8;
        i += 1;
    }
    inverse
};

/// Every byte times a constant, for undoing the mixing of columns.
const fn products(by: u8) -> [u8; 256] {
    let mut table = [0u8; 256];
    let mut i = 0;
    while i < 256 {
        table[i] = times(i as u8, by);
        i += 1;
    }
    table
}
const BY_9: [u8; 256] = products(9);
const BY_11: [u8; 256] = products(11);
const BY_13: [u8; 256] = products(13);
const BY_14: [u8; 256] = products(14);

/// AES with a key of 16 or 32 bytes.
pub(crate) struct Aes {
    /// A key of 16 bytes for each round, and one before the first.
    round_keys: Vec<[u8; 16]>,
}

impl Aes {
    /// `None` if the key is not 16 or 32 bytes long.
    pub fn new(key: &[u8]) -> Option<Self> {
        let words_in_key = match key.len() {
            16 => 4,
            32 => 8,
            _ => return None,
        };
        let rounds = words_in_key + 6;
        let mut words: Vec<[u8; 4]> = key.as_chunks::<4>().0.to_vec();
        let mut round_constant = 1u8;
        for i in words_in_key..4 * (rounds + 1) {
            let mut word = words[i - 1];
            if i % words_in_key == 0 {
                word.rotate_left(1);
                word = word.map(|byte| SBOX[usize::from(byte)]);
                word[0] ^= round_constant;
                round_constant = times_x(round_constant);
            } else if words_in_key > 6 && i % words_in_key == 4 {
                word = word.map(|byte| SBOX[usize::from(byte)]);
            }
            let before = words[i - words_in_key];
            words.push(std::array::from_fn(|b| before[b] ^ word[b]));
        }
        let round_keys =
            words.as_chunks::<4>().0.iter().map(|four| std::array::from_fn(|i| four[i / 4][i % 4]));
        Some(Self { round_keys: round_keys.collect() })
    }

    fn add_key(block: &mut [u8; 16], key: &[u8; 16]) {
        block.iter_mut().zip(key).for_each(|(byte, key)| *byte ^= key);
    }

    /// Encrypt one block. (The bytes of a block are four columns of
    /// four; byte `r + 4 * c` is in row `r`, column `c`.)
    pub fn encrypt_block(&self, block: &mut [u8; 16]) {
        let last = self.round_keys.len() - 1;
        Self::add_key(block, &self.round_keys[0]);
        for (round, key) in self.round_keys.iter().enumerate().skip(1) {
            // Substitute, and shift row `r` left by `r`.
            let from = *block;
            for (i, byte) in block.iter_mut().enumerate() {
                *byte = SBOX[usize::from(from[(i + 4 * (i % 4)) % 16])];
            }
            if round < last {
                for column in block.as_chunks_mut::<4>().0 {
                    let [a, b, c, d] = *column;
                    let all = a ^ b ^ c ^ d;
                    *column = [
                        a ^ all ^ times_x(a ^ b),
                        b ^ all ^ times_x(b ^ c),
                        c ^ all ^ times_x(c ^ d),
                        d ^ all ^ times_x(d ^ a),
                    ];
                }
            }
            Self::add_key(block, key);
        }
    }

    /// Decrypt one block.
    pub fn decrypt_block(&self, block: &mut [u8; 16]) {
        let last = self.round_keys.len() - 1;
        Self::add_key(block, &self.round_keys[last]);
        for (round, key) in self.round_keys[..last].iter().enumerate().rev() {
            // Shift row `r` right by `r`, and substitute back.
            let from = *block;
            for (i, byte) in block.iter_mut().enumerate() {
                *byte = INVERSE_SBOX[usize::from(from[(i + 16 - 4 * (i % 4)) % 16])];
            }
            Self::add_key(block, key);
            if round > 0 {
                for column in block.as_chunks_mut::<4>().0 {
                    let [a, b, c, d] = column.map(usize::from);
                    *column = [
                        BY_14[a] ^ BY_11[b] ^ BY_13[c] ^ BY_9[d],
                        BY_9[a] ^ BY_14[b] ^ BY_11[c] ^ BY_13[d],
                        BY_13[a] ^ BY_9[b] ^ BY_14[c] ^ BY_11[d],
                        BY_11[a] ^ BY_13[b] ^ BY_9[c] ^ BY_14[d],
                    ];
                }
            }
        }
    }

    /// Decrypt whole blocks chained together (CBC), the first with
    /// `start`. Bytes after the last whole block are dropped.
    pub fn decrypt_chain(&self, start: [u8; 16], data: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(data.len());
        let mut previous = start;
        for block in data.as_chunks::<16>().0 {
            let mut plain = *block;
            self.decrypt_block(&mut plain);
            plain.iter_mut().zip(previous).for_each(|(byte, before)| *byte ^= before);
            out.extend(plain);
            previous = *block;
        }
        out
    }

    /// Encrypt whole blocks chained together (CBC), the first with
    /// `start`. Bytes after the last whole block are dropped.
    pub fn encrypt_chain(&self, start: [u8; 16], data: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(data.len());
        let mut previous = start;
        for block in data.as_chunks::<16>().0 {
            let mut coded: [u8; 16] = std::array::from_fn(|i| block[i] ^ previous[i]);
            self.encrypt_block(&mut coded);
            out.extend(coded);
            previous = coded;
        }
        out
    }
}

impl std::fmt::Debug for Aes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Aes").finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    fn bytes(hex: &str) -> Vec<u8> {
        (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect()
    }

    #[test]
    fn hashes_of_known_messages() {
        let long = "a".repeat(1000);
        for (message, md5_of, sha256_of) in [
            (
                "",
                "d41d8cd98f00b204e9800998ecf8427e",
                "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            ),
            (
                "abc",
                "900150983cd24fb0d6963f7d28e17f72",
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            ),
            (
                long.as_str(),
                "cabe45dcc9ae5b66ba86600cca6b8ba8",
                "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3",
            ),
        ] {
            assert_eq!(hex(&md5(message.as_bytes())), md5_of);
            assert_eq!(hex(&sha256(message.as_bytes())), sha256_of);
        }
        assert_eq!(hex(&sha384(b"abc")), "cb00753f45a35e8bb5a03d699ac65007272c32ab0eded1631a8b605a43ff5bed8086072ba1e7cc2358baeca134c825a7");
        assert_eq!(hex(&sha512(b"abc")), "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f");
        assert_eq!(hex(&sha512(long.as_bytes())), "67ba5535a46e3f86dbfbed8cbbaf0125c76ed549ff8b0b9e03e0c88cf90fa634fa7b12b47d77b694de488ace8d9a65967dc96df599727d3292a8d9d447709c97");
        // Lengths around the end of a block, where the padding changes.
        assert_eq!(hex(&md5(&[b'x'; 55])), "04364420e25c512fd958a70738aa8f72");
        assert_eq!(hex(&md5(&[b'x'; 56])), "668a72d5ba17f08e62dabcafad6db14b");
        assert_eq!(
            hex(&sha256(&[b'x'; 64])),
            "7ce100971f64e7001e8fe5a51973ecdfe1ced42befe7ee8d5fd6219506b5393c"
        );
        assert_eq!(hex(&sha512(&[b'x'; 112])), "a3722b515ef40c910f2419f6e0da8ca51d410114ce6272faae64045f9e9f630e7fa8dd5a3243c9860b899d148c3da4bc0f9e07454542604d030bb55531fe0d5b");
        assert_eq!(hex(&sha384(&[b'x'; 111])), "dfec6588f894c2b089119e1884a23941e5aa69ed38702839cf7352ac6d155d315693bb5d26b7468d8b69ecf4631ef419");
    }

    #[test]
    fn rc4_of_a_known_text() {
        assert_eq!(hex(&rc4(b"Key", b"Plaintext")), "bbf316e8d940af0ad3");
        assert_eq!(rc4(b"Key", &rc4(b"Key", b"there and back")), b"there and back");
    }

    #[test]
    fn aes_of_the_blocks_of_the_standard() {
        // FIPS 197, appendix C.
        let plain = bytes("00112233445566778899aabbccddeeff");
        for (key, coded) in [
            ("000102030405060708090a0b0c0d0e0f", "69c4e0d86a7b0430d8cdb78070b4c55a"),
            (
                "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f",
                "8ea2b7ca516745bfeafc49904b496089",
            ),
        ] {
            let aes = Aes::new(&bytes(key)).unwrap();
            let mut block: [u8; 16] = plain.clone().try_into().unwrap();
            aes.encrypt_block(&mut block);
            assert_eq!(hex(&block), coded);
            aes.decrypt_block(&mut block);
            assert_eq!(block.to_vec(), plain);
        }
        assert_eq!((SBOX[0], SBOX[1], SBOX[0x53], INVERSE_SBOX[0x63]), (0x63, 0x7c, 0xed, 0));
        assert!(Aes::new(&[0; 24]).is_none());
        // Chained: three blocks there and back, and a known answer
        // (NIST SP 800-38A, F.2.1, the first block).
        let aes = Aes::new(&bytes("2b7e151628aed2a6abf7158809cf4f3c")).unwrap();
        let start: [u8; 16] = bytes("000102030405060708090a0b0c0d0e0f").try_into().unwrap();
        let text: Vec<u8> = (0..48).collect();
        assert_eq!(aes.decrypt_chain(start, &aes.encrypt_chain(start, &text)), text);
        let coded = aes.encrypt_chain(start, &bytes("6bc1bee22e409f96e93d7e117393172a"));
        assert_eq!(hex(&coded), "7649abac8119b246cee98e9b12e9197d");
    }
}
