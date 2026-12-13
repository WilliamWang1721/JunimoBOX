//! Lean, zero-dependency cryptographic primitives for JunimoBox Co-op:
//! - SHA-256 (FIPS 180-4) & HMAC-SHA256 / HKDF-SHA256 (RFC 5869)
//! - X25519 ephemeral key exchange (RFC 7748)
//! - ChaCha20-Poly1305 AEAD (RFC 8439)
//! - OS CSPRNG & Mod content digest helpers

use std::fs;
use std::path::Path;

pub const CIPHER_SUITE_NAME: &str = "X25519-ChaCha20Poly1305";
pub const AEAD_TAG_LEN: usize = 16;

// ============================================================================
// OS CSPRNG (zero external crates)
// ============================================================================

pub fn fill_random(dest: &mut [u8]) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::io::Read;
        let mut f = fs::File::open("/dev/urandom")
            .map_err(|e| format!("无法读取系统随机数源: {e}"))?;
        f.read_exact(dest)
            .map_err(|e| format!("读取系统随机数失败: {e}"))?;
        Ok(())
    }
    #[cfg(windows)]
    {
        #[link(name = "bcrypt")]
        extern "system" {
            fn BCryptGenRandom(
                h_algorithm: *mut core::ffi::c_void,
                pb_buffer: *mut u8,
                cb_buffer: u32,
                dw_flags: u32,
            ) -> i32;
        }
        const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 0x0000_0002;
        let status = unsafe {
            BCryptGenRandom(
                core::ptr::null_mut(),
                dest.as_mut_ptr(),
                dest.len() as u32,
                BCRYPT_USE_SYSTEM_PREFERRED_RNG,
            )
        };
        if status == 0 {
            Ok(())
        } else {
            Err(format!("BCryptGenRandom 失败: 0x{:08x}", status))
        }
    }
}

// ============================================================================
// SHA-256 (FIPS 180-4) + HMAC-SHA256 + HKDF-SHA256 (RFC 5869)
// ============================================================================

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub struct Sha256 {
    state: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_len: u64,
}

impl Sha256 {
    pub fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
                0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
            ],
            buf: [0u8; 64],
            buf_len: 0,
            total_len: 0,
        }
    }

    pub fn update(&mut self, mut data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                Self::compress(&mut self.state, &block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            Self::compress(&mut self.state, &block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    pub fn finalize(mut self) -> [u8; 32] {
        let bit_len = self.total_len.wrapping_mul(8);
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            for b in &mut self.buf[self.buf_len..64] {
                *b = 0;
            }
            let block = self.buf;
            Self::compress(&mut self.state, &block);
            self.buf_len = 0;
        }
        for b in &mut self.buf[self.buf_len..56] {
            *b = 0;
        }
        self.buf[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let block = self.buf;
        Self::compress(&mut self.state, &block);

        let mut out = [0u8; 32];
        for (i, w) in self.state.iter().enumerate() {
            out[i * 4..(i + 1) * 4].copy_from_slice(&w.to_be_bytes());
        }
        out
    }

    fn compress(state: &mut [u32; 8], block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = h.wrapping_add(s1).wrapping_add(ch).wrapping_add(SHA256_K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(h);
    }
}

pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(data);
    h.finalize()
}

pub fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        k[..32].copy_from_slice(&sha256(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 {
        ipad[i] ^= k[i];
        opad[i] ^= k[i];
    }
    let mut inner = Sha256::new();
    inner.update(&ipad);
    inner.update(data);
    let inner_hash = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(&opad);
    outer.update(&inner_hash);
    outer.finalize()
}

pub fn hkdf_sha256_expand_64(ikm: &[u8], salt: &[u8], info: &[u8]) -> [u8; 64] {
    let prk = hmac_sha256(salt, ikm);
    let mut t1_in = Vec::with_capacity(info.len() + 1);
    t1_in.extend_from_slice(info);
    t1_in.push(1);
    let t1 = hmac_sha256(&prk, &t1_in);

    let mut t2_in = Vec::with_capacity(32 + info.len() + 1);
    t2_in.extend_from_slice(&t1);
    t2_in.extend_from_slice(info);
    t2_in.push(2);
    let t2 = hmac_sha256(&prk, &t2_in);

    let mut out = [0u8; 64];
    out[..32].copy_from_slice(&t1);
    out[32..].copy_from_slice(&t2);
    out
}

pub fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0x0f) as usize] as char);
    }
    s
}

// ============================================================================
// X25519 (RFC 7748) — Constant-time 16-limb field arithmetic (TweetNaCl form)
// ============================================================================

type Gf = [i64; 16];

const GF_ZERO: Gf = [0; 16];
const GF_ONE: Gf = [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
const GF_121665: Gf = [0xdb41, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

fn car25519(o: &mut Gf) {
    for i in 0..16 {
        o[i] += 1 << 16;
        let c = o[i] >> 16;
        if i < 15 {
            o[i + 1] += c - 1;
        } else {
            o[0] += 38 * (c - 1);
        }
        o[i] -= c << 16;
    }
}

fn sel25519(p: &mut Gf, q: &mut Gf, b: i64) {
    let c = !(b - 1);
    for i in 0..16 {
        let t = c & (p[i] ^ q[i]);
        p[i] ^= t;
        q[i] ^= t;
    }
}

fn unpack25519(n: &[u8; 32]) -> Gf {
    let mut o = [0i64; 16];
    for i in 0..16 {
        o[i] = (n[2 * i] as i64) + ((n[2 * i + 1] as i64) << 8);
    }
    o[15] &= 0x7fff;
    o
}

fn pack25519(n: &Gf) -> [u8; 32] {
    let mut t = *n;
    car25519(&mut t);
    car25519(&mut t);
    car25519(&mut t);
    let mut m = [0i64; 16];
    for _ in 0..2 {
        m[0] = t[0] - 0xffed;
        for i in 1..15 {
            m[i] = t[i] - 0xffff - ((m[i - 1] >> 16) & 1);
            m[i - 1] &= 0xffff;
        }
        m[15] = t[15] - 0x7fff - ((m[14] >> 16) & 1);
        let b = (m[15] >> 16) & 1;
        m[14] &= 0xffff;
        sel25519(&mut t, &mut m, 1 - b);
    }
    let mut o = [0u8; 32];
    for i in 0..16 {
        o[2 * i] = (t[i] & 0xff) as u8;
        o[2 * i + 1] = ((t[i] >> 8) & 0xff) as u8;
    }
    o
}

fn gf_add(a: &Gf, b: &Gf) -> Gf {
    let mut o = [0i64; 16];
    for i in 0..16 {
        o[i] = a[i] + b[i];
    }
    o
}

fn gf_sub(a: &Gf, b: &Gf) -> Gf {
    let mut o = [0i64; 16];
    for i in 0..16 {
        o[i] = a[i] - b[i];
    }
    o
}

fn gf_mul(a: &Gf, b: &Gf) -> Gf {
    let mut t = [0i64; 31];
    for i in 0..16 {
        for j in 0..16 {
            t[i + j] += a[i] * b[j];
        }
    }
    for i in 0..15 {
        t[i] += 38 * t[i + 16];
    }
    let mut o = [0i64; 16];
    o.copy_from_slice(&t[..16]);
    car25519(&mut o);
    car25519(&mut o);
    o
}

fn gf_sq(a: &Gf) -> Gf {
    gf_mul(a, a)
}

fn gf_inv(i: &Gf) -> Gf {
    let mut c = *i;
    for a in (0..=253).rev() {
        c = gf_sq(&c);
        if a != 2 && a != 4 {
            c = gf_mul(&c, i);
        }
    }
    c
}

pub fn x25519(scalar: &[u8; 32], point: &[u8; 32]) -> [u8; 32] {
    let mut z = *scalar;
    z[0] &= 248;
    z[31] &= 127;
    z[31] |= 64;

    let x = unpack25519(point);
    let mut a = GF_ONE;
    let mut b = x;
    let mut c = GF_ZERO;
    let mut d = GF_ONE;

    for i in (0..=254).rev() {
        let r = ((z[i >> 3] >> (i & 7)) & 1) as i64;
        sel25519(&mut a, &mut b, r);
        sel25519(&mut c, &mut d, r);
        let e = gf_add(&a, &c);
        let a2 = gf_sub(&a, &c);
        let c2 = gf_add(&b, &d);
        let b2 = gf_sub(&b, &d);
        let d2 = gf_sq(&e);
        let f = gf_sq(&a2);
        let a3 = gf_mul(&c2, &a2);
        let c3 = gf_mul(&b2, &e);
        let e2 = gf_add(&a3, &c3);
        let a4 = gf_sub(&a3, &c3);
        let b3 = gf_sq(&a4);
        let c4 = gf_sub(&d2, &f);
        let a5 = gf_mul(&c4, &GF_121665);
        let a6 = gf_add(&a5, &d2);
        let c5 = gf_mul(&c4, &a6);
        let a7 = gf_mul(&d2, &f);
        let d3 = gf_mul(&b3, &x);
        let b4 = gf_sq(&e2);
        a = a7;
        b = b4;
        c = c5;
        d = d3;
        sel25519(&mut a, &mut b, r);
        sel25519(&mut c, &mut d, r);
    }

    let c_inv = gf_inv(&c);
    let res = gf_mul(&a, &c_inv);
    pack25519(&res)
}

pub fn x25519_public_from_secret(secret: &[u8; 32]) -> [u8; 32] {
    let mut base = [0u8; 32];
    base[0] = 9;
    x25519(secret, &base)
}

// ============================================================================
// ChaCha20-Poly1305 AEAD (RFC 8439)
// ============================================================================

fn quarter_round(s: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
    s[a] = s[a].wrapping_add(s[b]);
    s[d] ^= s[a];
    s[d] = s[d].rotate_left(16);
    s[c] = s[c].wrapping_add(s[d]);
    s[b] ^= s[c];
    s[b] = s[b].rotate_left(12);
    s[a] = s[a].wrapping_add(s[b]);
    s[d] ^= s[a];
    s[d] = s[d].rotate_left(8);
    s[c] = s[c].wrapping_add(s[d]);
    s[b] ^= s[c];
    s[b] = s[b].rotate_left(7);
}

fn chacha20_block(key: &[u8; 32], counter: u32, nonce: &[u8; 12]) -> [u8; 64] {
    let mut state = [0u32; 16];
    state[0] = 0x6170_7865;
    state[1] = 0x3320_646e;
    state[2] = 0x7962_2d32;
    state[3] = 0x6b20_6574;
    for i in 0..8 {
        state[4 + i] = u32::from_le_bytes([
            key[i * 4],
            key[i * 4 + 1],
            key[i * 4 + 2],
            key[i * 4 + 3],
        ]);
    }
    state[12] = counter;
    for i in 0..3 {
        state[13 + i] = u32::from_le_bytes([
            nonce[i * 4],
            nonce[i * 4 + 1],
            nonce[i * 4 + 2],
            nonce[i * 4 + 3],
        ]);
    }
    let mut w = state;
    for _ in 0..10 {
        quarter_round(&mut w, 0, 4, 8, 12);
        quarter_round(&mut w, 1, 5, 9, 13);
        quarter_round(&mut w, 2, 6, 10, 14);
        quarter_round(&mut w, 3, 7, 11, 15);
        quarter_round(&mut w, 0, 5, 10, 15);
        quarter_round(&mut w, 1, 6, 11, 12);
        quarter_round(&mut w, 2, 7, 8, 13);
        quarter_round(&mut w, 3, 4, 9, 14);
    }
    let mut out = [0u8; 64];
    for i in 0..16 {
        out[i * 4..(i + 1) * 4].copy_from_slice(&w[i].wrapping_add(state[i]).to_le_bytes());
    }
    out
}

fn chacha20_xor(key: &[u8; 32], counter: u32, nonce: &[u8; 12], data: &mut [u8]) {
    let mut ctr = counter;
    for chunk in data.chunks_mut(64) {
        let ks = chacha20_block(key, ctr, nonce);
        for (b, k) in chunk.iter_mut().zip(ks.iter()) {
            *b ^= *k;
        }
        ctr = ctr.wrapping_add(1);
    }
}

fn poly1305_mac(key: &[u8; 32], msg: &[u8]) -> [u8; 16] {
    let r0 = u32::from_le_bytes([key[0], key[1], key[2], key[3]]) & 0x0fff_ffff;
    let r1 = u32::from_le_bytes([key[4], key[5], key[6], key[7]]) & 0x0fff_fffc;
    let r2 = u32::from_le_bytes([key[8], key[9], key[10], key[11]]) & 0x0fff_fffc;
    let r3 = u32::from_le_bytes([key[12], key[13], key[14], key[15]]) & 0x0fff_fffc;

    // 26-bit limb Poly1305
    let r = [
        (r0 & 0x3ff_ffff) as u64,
        (((r0 >> 26) | (r1 << 6)) & 0x3ff_ffff) as u64,
        (((r1 >> 20) | (r2 << 12)) & 0x3ff_ffff) as u64,
        (((r2 >> 14) | (r3 << 18)) & 0x3ff_ffff) as u64,
        (r3 >> 8) as u64,
    ];
    let s1 = r[1] * 5;
    let s2 = r[2] * 5;
    let s3 = r[3] * 5;
    let s4 = r[4] * 5;

    let mut h = [0u64; 5];
    for chunk in msg.chunks(16) {
        let mut block = [0u8; 17];
        block[..chunk.len()].copy_from_slice(chunk);
        block[chunk.len()] = 1;

        let t0 = u32::from_le_bytes([block[0], block[1], block[2], block[3]]) as u64;
        let t1 = u32::from_le_bytes([block[4], block[5], block[6], block[7]]) as u64;
        let t2 = u32::from_le_bytes([block[8], block[9], block[10], block[11]]) as u64;
        let t3 = u32::from_le_bytes([block[12], block[13], block[14], block[15]]) as u64;
        let hibit = (block[16] as u64) << 24;

        h[0] += t0 & 0x3ff_ffff;
        h[1] += ((t0 >> 26) | (t1 << 6)) & 0x3ff_ffff;
        h[2] += ((t1 >> 20) | (t2 << 12)) & 0x3ff_ffff;
        h[3] += ((t2 >> 14) | (t3 << 18)) & 0x3ff_ffff;
        h[4] += (t3 >> 8) | hibit;

        let d0 = h[0] * r[0] + h[1] * s4 + h[2] * s3 + h[3] * s2 + h[4] * s1;
        let mut d1 = h[0] * r[1] + h[1] * r[0] + h[2] * s4 + h[3] * s3 + h[4] * s2;
        let mut d2 = h[0] * r[2] + h[1] * r[1] + h[2] * r[0] + h[3] * s4 + h[4] * s3;
        let mut d3 = h[0] * r[3] + h[1] * r[2] + h[2] * r[1] + h[3] * r[0] + h[4] * s4;
        let mut d4 = h[0] * r[4] + h[1] * r[3] + h[2] * r[2] + h[3] * r[1] + h[4] * r[0];

        let mut c = d0 >> 26;
        h[0] = d0 & 0x3ff_ffff;
        d1 += c;
        c = d1 >> 26;
        h[1] = d1 & 0x3ff_ffff;
        d2 += c;
        c = d2 >> 26;
        h[2] = d2 & 0x3ff_ffff;
        d3 += c;
        c = d3 >> 26;
        h[3] = d3 & 0x3ff_ffff;
        d4 += c;
        c = d4 >> 26;
        h[4] = d4 & 0x3ff_ffff;
        h[0] += c * 5;
        c = h[0] >> 26;
        h[0] &= 0x3ff_ffff;
        h[1] += c;
    }

    let mut c = h[1] >> 26;
    h[1] &= 0x3ff_ffff;
    h[2] += c;
    c = h[2] >> 26;
    h[2] &= 0x3ff_ffff;
    h[3] += c;
    c = h[3] >> 26;
    h[3] &= 0x3ff_ffff;
    h[4] += c;
    c = h[4] >> 26;
    h[4] &= 0x3ff_ffff;
    h[0] += c * 5;
    c = h[0] >> 26;
    h[0] &= 0x3ff_ffff;
    h[1] += c;

    let mut g = [0u64; 5];
    g[0] = h[0].wrapping_add(5);
    c = g[0] >> 26;
    g[0] &= 0x3ff_ffff;
    g[1] = h[1].wrapping_add(c);
    c = g[1] >> 26;
    g[1] &= 0x3ff_ffff;
    g[2] = h[2].wrapping_add(c);
    c = g[2] >> 26;
    g[2] &= 0x3ff_ffff;
    g[3] = h[3].wrapping_add(c);
    c = g[3] >> 26;
    g[3] &= 0x3ff_ffff;
    g[4] = h[4].wrapping_add(c).wrapping_sub(1 << 26);

    let mask = (g[4] >> 63).wrapping_sub(1);
    for i in 0..5 {
        h[i] = (h[i] & !mask) | (g[i] & mask);
    }

    let mut f0 = ((h[0]) | (h[1] << 26)) & 0xffff_ffff;
    let mut f1 = ((h[1] >> 6) | (h[2] << 20)) & 0xffff_ffff;
    let mut f2 = ((h[2] >> 12) | (h[3] << 14)) & 0xffff_ffff;
    let mut f3 = ((h[3] >> 18) | (h[4] << 8)) & 0xffff_ffff;

    f0 += u32::from_le_bytes([key[16], key[17], key[18], key[19]]) as u64;
    f1 += (f0 >> 32) + u32::from_le_bytes([key[20], key[21], key[22], key[23]]) as u64;
    f2 += (f1 >> 32) + u32::from_le_bytes([key[24], key[25], key[26], key[27]]) as u64;
    f3 += (f2 >> 32) + u32::from_le_bytes([key[28], key[29], key[30], key[31]]) as u64;

    let mut tag = [0u8; 16];
    tag[0..4].copy_from_slice(&(f0 as u32).to_le_bytes());
    tag[4..8].copy_from_slice(&(f1 as u32).to_le_bytes());
    tag[8..12].copy_from_slice(&(f2 as u32).to_le_bytes());
    tag[12..16].copy_from_slice(&(f3 as u32).to_le_bytes());
    tag
}

fn poly1305_aead_tag(key: &[u8; 32], nonce: &[u8; 12], aad: &[u8], ciphertext: &[u8]) -> [u8; 16] {
    let otk_block = chacha20_block(key, 0, nonce);
    let mut otk = [0u8; 32];
    otk.copy_from_slice(&otk_block[..32]);

    let aad_pad = (16 - (aad.len() % 16)) % 16;
    let ct_pad = (16 - (ciphertext.len() % 16)) % 16;
    let mut mac_data = Vec::with_capacity(aad.len() + aad_pad + ciphertext.len() + ct_pad + 16);
    mac_data.extend_from_slice(aad);
    mac_data.resize(mac_data.len() + aad_pad, 0);
    mac_data.extend_from_slice(ciphertext);
    mac_data.resize(mac_data.len() + ct_pad, 0);
    mac_data.extend_from_slice(&(aad.len() as u64).to_le_bytes());
    mac_data.extend_from_slice(&(ciphertext.len() as u64).to_le_bytes());
    poly1305_mac(&otk, &mac_data)
}

pub fn chacha20_poly1305_seal(
    key: &[u8; 32],
    nonce: &[u8; 12],
    aad: &[u8],
    plaintext: &[u8],
) -> Vec<u8> {
    let mut out = Vec::with_capacity(plaintext.len() + AEAD_TAG_LEN);
    out.extend_from_slice(plaintext);
    chacha20_xor(key, 1, nonce, &mut out);
    let tag = poly1305_aead_tag(key, nonce, aad, &out);
    out.extend_from_slice(&tag);
    out
}

pub fn chacha20_poly1305_open(
    key: &[u8; 32],
    nonce: &[u8; 12],
    aad: &[u8],
    sealed: &[u8],
) -> Option<Vec<u8>> {
    if sealed.len() < AEAD_TAG_LEN {
        return None;
    }
    let split = sealed.len() - AEAD_TAG_LEN;
    let (ct, recv_tag) = sealed.split_at(split);
    let expected = poly1305_aead_tag(key, nonce, aad, ct);
    let mut diff = 0u8;
    for (a, b) in expected.iter().zip(recv_tag.iter()) {
        diff |= a ^ b;
    }
    if diff != 0 {
        return None;
    }
    let mut pt = ct.to_vec();
    chacha20_xor(key, 1, nonce, &mut pt);
    Some(pt)
}

// ============================================================================
// High-Level Co-op Session Keypair & AEAD Channel
// ============================================================================

#[derive(Clone)]
pub struct CoopKeypair {
    pub secret: [u8; 32],
    pub public: [u8; 32],
}

impl CoopKeypair {
    pub fn generate() -> Result<Self, String> {
        let mut secret = [0u8; 32];
        fill_random(&mut secret)?;
        let public = x25519_public_from_secret(&secret);
        Ok(Self { secret, public })
    }
}

/// Local pairing credential exported only after encrypted room admission.
#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FriendPairKey([u8; 32]);

impl std::fmt::Debug for FriendPairKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FriendPairKey([redacted])")
    }
}

impl FriendPairKey {
    pub fn lookup(self) -> [u8; 16] {
        hmac_sha256(&self.0, b"JunimoBox-friends-lookup-v1")[..16].try_into().expect("fixed length")
    }

    fn proof_msg(challenge: &[u8; 32]) -> Vec<u8> {
        let mut bytes = b"JunimoBox-friends-reachability-v1".to_vec();
        bytes.extend_from_slice(challenge);
        bytes
    }

    pub fn proof(self, challenge: &[u8; 32]) -> [u8; 32] {
        let hmac_key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, &self.0);
        ring::hmac::sign(&hmac_key, &Self::proof_msg(challenge)).as_ref().try_into().expect("SHA-256")
    }

    pub fn verifies(self, challenge: &[u8; 32], proof: &[u8; 32]) -> bool {
        let hmac_key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, &self.0);
        ring::hmac::verify(&hmac_key, &Self::proof_msg(challenge), proof).is_ok()
    }

    fn invite_key(self) -> [u8; 32] {
        hmac_sha256(&self.0, b"JunimoBox-friends-invite-key-v1")
    }

    pub fn seal_invite(self, nonce: &[u8; 12], proof_challenge: &[u8; 32], body: &[u8]) -> Vec<u8> {
        chacha20_poly1305_seal(&self.invite_key(), nonce, proof_challenge, body)
    }

    pub fn open_invite(self, nonce: &[u8; 12], proof_challenge: &[u8; 32], body: &[u8]) -> Option<Vec<u8>> {
        chacha20_poly1305_open(&self.invite_key(), nonce, proof_challenge, body)
    }
}

#[derive(Clone)]
pub struct CoopSessionCipher {
    tx_key: [u8; 32],
    rx_key: [u8; 32],
    tx_counter: u64,
    rx_highest: u64,
    rx_window: u64,
    friend_pair_key: FriendPairKey,
    pub safety_fingerprint: String,
    pub(crate) mod_trust_code: String,
    pub verify_tag: [u8; 16],
}

impl CoopSessionCipher {
    pub fn derive(my_kp: &CoopKeypair, peer_pub: &[u8; 32], is_host: bool) -> Result<Self, String> {
        let shared = x25519(&my_kp.secret, peer_pub);
        if shared.iter().all(|&b| b == 0) {
            return Err("X25519 共享密钥无效（弱公钥）".into());
        }
        let (host_pub, guest_pub) = if is_host {
            (&my_kp.public, peer_pub)
        } else {
            (peer_pub, &my_kp.public)
        };
        let mut salt = [0u8; 64];
        salt[..32].copy_from_slice(host_pub);
        salt[32..].copy_from_slice(guest_pub);

        let keys = hkdf_sha256_expand_64(&shared, &salt, b"JunimoBox-Coop-v2-Keys");
        let friend_export = hkdf_sha256_expand_64(&shared, &salt, b"JunimoBox-friends-pair-v1");
        let friend_pair_key = FriendPairKey(friend_export[..32].try_into().expect("fixed length"));
        let mut h2g = [0u8; 32];
        let mut g2h = [0u8; 32];
        h2g.copy_from_slice(&keys[..32]);
        g2h.copy_from_slice(&keys[32..]);

        let fp_hash = hmac_sha256(&shared, &salt);
        let fp_hex = hex_encode(&fp_hash[..4]).to_uppercase();
        let safety_fingerprint = format!("{}-{}", &fp_hex[0..4], &fp_hex[4..8]);

        // This long out-of-band code is only for trusting a peer before
        // installing executable Mods. Keep the older short display fingerprint.
        let install_tag = hmac_sha256(&shared, b"JunimoBox-Coop-AutoMods-v1-Trust");
        let install_hex = hex_encode(&install_tag[..16]).to_uppercase();
        let mod_trust_code = install_hex.as_bytes().chunks_exact(8)
            .map(|group| std::str::from_utf8(group).expect("ASCII hex"))
            .collect::<Vec<_>>().join("-");
        let tag_full = hmac_sha256(&shared, b"JunimoBox-Coop-v2-Verify");
        let mut verify_tag = [0u8; 16];
        verify_tag.copy_from_slice(&tag_full[..16]);

        let (tx_key, rx_key) = if is_host { (h2g, g2h) } else { (g2h, h2g) };
        Ok(Self {
            tx_key,
            rx_key,
            tx_counter: 1,
            rx_highest: 0,
            rx_window: 0,
            friend_pair_key,
            safety_fingerprint,
            mod_trust_code,
            verify_tag,
        })
    }

    /// A displayed comparison code, not a credential. Bind fresh save-session
    /// challenges in role order, independently of friend and Mod approval.
    pub(crate) fn save_code(&self, host: u64, guest: u64) -> String {
        let mut context = b"JunimoBox-Coop-Saves-v1-Compare".to_vec();
        context.extend_from_slice(&host.to_be_bytes());
        context.extend_from_slice(&guest.to_be_bytes());
        let tag = hmac_sha256(&self.friend_pair_key.0, &context);
        tag[..16].chunks_exact(4).map(hex_encode).collect::<Vec<_>>().join("-").to_ascii_uppercase()
    }

    pub fn friend_pair_key(&self) -> FriendPairKey {
        self.friend_pair_key
    }

    pub fn seal_packet(&mut self, aad: &[u8], plaintext: &[u8]) -> Vec<u8> {
        let ctr = self.tx_counter;
        self.tx_counter = self.tx_counter.wrapping_add(1).max(1);
        let mut nonce = [0u8; 12];
        nonce[4..12].copy_from_slice(&ctr.to_be_bytes());
        let sealed = chacha20_poly1305_seal(&self.tx_key, &nonce, aad, plaintext);
        let mut out = Vec::with_capacity(8 + sealed.len());
        out.extend_from_slice(&ctr.to_be_bytes());
        out.extend_from_slice(&sealed);
        out
    }

    pub fn open_packet(&mut self, aad: &[u8], frame: &[u8]) -> Option<Vec<u8>> {
        if frame.len() < 8 + AEAD_TAG_LEN {
            return None;
        }
        let ctr = u64::from_be_bytes(frame[..8].try_into().ok()?);
        if ctr == 0 {
            return None;
        }
        // Reject replays and packets outside the 64-packet out-of-order window
        if ctr <= self.rx_highest {
            let diff = self.rx_highest - ctr;
            if diff >= 64 || (self.rx_window & (1u64 << diff)) != 0 {
                return None;
            }
        }
        let mut nonce = [0u8; 12];
        nonce[4..12].copy_from_slice(&ctr.to_be_bytes());
        let pt = chacha20_poly1305_open(&self.rx_key, &nonce, aad, &frame[8..])?;
        if ctr > self.rx_highest {
            let shift = ctr - self.rx_highest;
            self.rx_window = if shift >= 64 {
                1u64
            } else {
                (self.rx_window << shift) | 1u64
            };
            self.rx_highest = ctr;
        } else {
            let diff = self.rx_highest - ctr;
            self.rx_window |= 1u64 << diff;
        }
        Some(pt)
    }
}

/// Deterministic fingerprint of regular files, including nested content pack assets.
pub fn compute_mod_content_hash(mod_dir: &Path) -> String {
    use std::io::{self, Read};
    fn walk(root: &Path, current: &Path, h: &mut Sha256, depth: usize) -> io::Result<()> {
        if depth > 64 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "mod tree too deep"));
        }
        let mut entries = fs::read_dir(current)?.collect::<io::Result<Vec<_>>>()?;
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let name = e.file_name();
            if name == ".DS_Store" || name == "__MACOSX" {
                continue;
            }
            let p = e.path();
            let meta = fs::symlink_metadata(&p)?;
            if crate::util::is_symlink_or_reparse_point(&meta) {
                continue;
            }
            if meta.is_dir() {
                walk(root, &p, h, depth + 1)?;
            } else if meta.is_file() {
                let relative = p.strip_prefix(root).expect("descendant of mod root")
                    .components().map(|part| part.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>().join("/");
                let mut file = fs::File::open(&p)?;
                let mut file_hash = Sha256::new();
                let mut buf = [0; 16 * 1024];
                loop {
                    let count = file.read(&mut buf)?;
                    if count == 0 { break; }
                    file_hash.update(&buf[..count]);
                }
                h.update(&(relative.len() as u64).to_le_bytes());
                h.update(relative.as_bytes());
                h.update(&file_hash.finalize());
            }
        }
        Ok(())
    }

    let mut h = Sha256::new();
    h.update(b"JunimoBOX mod files v2");
    if walk(mod_dir, mod_dir, &mut h, 0).is_err() {
        return String::new();
    }
    hex_encode(&h.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digest_changes_with_same_length_nested_asset() {
        let root = crate::util::unique_temp_path("junimobox-mod-hash", "");
        let _guard = crate::util::TempPathGuard::new(root.clone());
        let assets = root.join("assets/pack");
        fs::create_dir_all(&assets).unwrap();
        let path = assets.join("note.txt");
        fs::write(&path, b"first").unwrap();
        let original = compute_mod_content_hash(&root);
        assert_eq!(original.len(), 64);
        fs::write(&path, b"later").unwrap();
        assert_ne!(compute_mod_content_hash(&root), original);
    }

    #[test]
    fn rfc7748_x25519_test_vector() {
        let alice_sk = [
            0x77, 0x07, 0x6d, 0x0a, 0x73, 0x18, 0xa5, 0x7d, 0x3c, 0x16, 0xc1, 0x72, 0x51, 0xb2,
            0x66, 0x45, 0xdf, 0x4c, 0x2f, 0x87, 0xeb, 0xc0, 0x99, 0x2a, 0xb1, 0x77, 0xfb, 0xa5,
            0x1d, 0xb9, 0x2c, 0x2a,
        ];
        let bob_sk = [
            0x5d, 0xab, 0x08, 0x7e, 0x62, 0x4a, 0x8a, 0x4b, 0x79, 0xe1, 0x7f, 0x8b, 0x83, 0x80,
            0x0e, 0xe6, 0x6f, 0x3b, 0xb1, 0x29, 0x26, 0x18, 0xb6, 0xfd, 0x1c, 0x2f, 0x8b, 0x27,
            0xff, 0x88, 0xe0, 0xeb,
        ];
        let alice_pk = x25519_public_from_secret(&alice_sk);
        let bob_pk = x25519_public_from_secret(&bob_sk);
        let expected_alice_pk = "8520f0098930a754748b7ddcb43ef75a0dbf3a0d26381af4eba4a98eaa9b4e6a";
        let expected_bob_pk = "de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f";
        let expected_shared = "4a5d9d5ba4ce2de1728e3bf480350f25e07e21c947d19e3376f09b3c1e161742";

        assert_eq!(hex_encode(&alice_pk), expected_alice_pk);
        assert_eq!(hex_encode(&bob_pk), expected_bob_pk);
        assert_eq!(hex_encode(&x25519(&alice_sk, &bob_pk)), expected_shared);
        assert_eq!(hex_encode(&x25519(&bob_sk, &alice_pk)), expected_shared);
    }

    #[test]
    fn rfc8439_chacha20_poly1305_test_vector() {
        let key = [
            0x80, 0x81, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x8b, 0x8c, 0x8d,
            0x8e, 0x8f, 0x90, 0x91, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0x9b,
            0x9c, 0x9d, 0x9e, 0x9f,
        ];
        let nonce = [
            0x07, 0x00, 0x00, 0x00, 0x40, 0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x47,
        ];
        let aad = [0x50, 0x51, 0x52, 0x53, 0xc0, 0xc1, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7];
        let pt = b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.";
        let sealed = chacha20_poly1305_seal(&key, &nonce, &aad, pt);
        let tag_hex = hex_encode(&sealed[sealed.len() - 16..]);
        assert_eq!(tag_hex, "1ae10b594f09e26a7e902ecbd0600691");
        let opened = chacha20_poly1305_open(&key, &nonce, &aad, &sealed).expect("decrypt ok");
        assert_eq!(opened, pt);
    }

    #[test]
    fn session_cipher_roundtrip_and_fingerprint_match() {
        let host_kp = CoopKeypair::generate().unwrap();
        let guest_kp = CoopKeypair::generate().unwrap();
        let mut host_c = CoopSessionCipher::derive(&host_kp, &guest_kp.public, true).unwrap();
        let mut guest_c = CoopSessionCipher::derive(&guest_kp, &host_kp.public, false).unwrap();
        assert_eq!(host_c.safety_fingerprint, guest_c.safety_fingerprint);
        assert_eq!(host_c.mod_trust_code, guest_c.mod_trust_code);
        assert_eq!(host_c.mod_trust_code.replace('-', "").len(), 32);
        assert_eq!(host_c.verify_tag, guest_c.verify_tag);

        let frame = host_c.seal_packet(b"JBDT", b"stardew-udp-payload");
        let plain = guest_c.open_packet(b"JBDT", &frame).expect("guest decrypts host");
        assert_eq!(plain, b"stardew-udp-payload");
        assert!(guest_c.open_packet(b"WRONG", &frame).is_none());
    }

    #[test]
    fn rejects_replayed_and_stale_packets() {
        let host_kp = CoopKeypair::generate().unwrap();
        let guest_kp = CoopKeypair::generate().unwrap();
        let mut tx = CoopSessionCipher::derive(&host_kp, &guest_kp.public, true).unwrap();
        let mut rx = CoopSessionCipher::derive(&guest_kp, &host_kp.public, false).unwrap();

        let p1 = tx.seal_packet(b"aad", b"msg1");
        let p2 = tx.seal_packet(b"aad", b"msg2");
        let p3 = tx.seal_packet(b"aad", b"msg3");

        // Out-of-order delivery within 64-packet window succeeds
        assert_eq!(rx.open_packet(b"aad", &p3).as_deref(), Some(&b"msg3"[..]));
        assert_eq!(rx.open_packet(b"aad", &p1).as_deref(), Some(&b"msg1"[..]));
        assert_eq!(rx.open_packet(b"aad", &p2).as_deref(), Some(&b"msg2"[..]));

        // Replaying any already-seen packet is rejected
        assert_eq!(rx.open_packet(b"aad", &p1), None);
        assert_eq!(rx.open_packet(b"aad", &p2), None);
        assert_eq!(rx.open_packet(b"aad", &p3), None);

        // Advance beyond 64-packet window
        for _ in 0..70 {
            let p = tx.seal_packet(b"aad", b"advance");
            assert!(rx.open_packet(b"aad", &p).is_some());
        }
        assert_eq!(rx.open_packet(b"aad", &p1), None);
    }
}
