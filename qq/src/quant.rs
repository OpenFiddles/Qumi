//! GGML quantized tensor dequantization — real block decoding.
//!
//! Layouts follow ggml's block structs (llama.cpp ggml-common.h):
//!   Q4_0  block 32:  f16 d, u8 qs[16]                 (18 B)
//!   Q4_1  block 32:  f16 d, f16 m, u8 qs[16]          (20 B)
//!   Q5_0  block 32:  f16 d, u32 qh, u8 qs[16]         (22 B)
//!   Q5_1  block 32:  f16 d, f16 m, u32 qh, u8 qs[16]  (24 B)
//!   Q8_0  block 32:  f16 d, i8 qs[32]                 (34 B)
//!   Q4_K  super 256: f16 d, f16 dmin, u8 scales[12],
//!                    u8 qs[128]                       (144 B)
//!   Q5_K  super 256: f16 d, f16 dmin, u8 scales[12],
//!                    u8 qh[32], u8 qs[128]            (176 B)
//!   Q6_K  super 256: u8 ql[128], u8 qh[64], i8 scales[16],
//!                    f16 d                            (210 B)
//! F32/F16/BF16 pass through the same entry point. Anything else
//! (IQ*, Q2_K, Q3_K, Q8_K, Q8_1, ints) is refused by name — never
//! approximated silently. Dequantized output is f32; callers cap
//! total params so RAM stays bounded (see model::TinyLlama).

pub fn f16_to_f32(bits: u16) -> f32 {
    let sign = ((bits >> 15) & 1) as u32;
    let exp = ((bits >> 10) & 0x1f) as i32;
    let frac = (bits & 0x3ff) as u32;
    let value = if exp == 0 {
        (frac as f32 / 1024.0) * 2f32.powi(-14)
    } else if exp == 31 {
        if frac == 0 { f32::INFINITY } else { f32::NAN }
    } else {
        (1.0 + frac as f32 / 1024.0) * 2f32.powi(exp - 15)
    };
    if sign == 1 { -value } else { value }
}

fn f16_at(b: &[u8], off: usize) -> f32 {
    f16_to_f32(u16::from_le_bytes([b[off], b[off + 1]]))
}

/// (elements per block, bytes per block) for supported types.
pub fn block_spec(ggml_type: u32) -> Option<(usize, usize)> {
    Some(match ggml_type {
        0 => (1, 4),    // F32
        1 => (1, 2),    // F16
        2 => (32, 18),  // Q4_0
        3 => (32, 20),  // Q4_1
        6 => (32, 22),  // Q5_0
        7 => (32, 24),  // Q5_1
        8 => (32, 34),  // Q8_0
        12 => (256, 144), // Q4_K
        13 => (256, 176), // Q5_K
        14 => (256, 210), // Q6_K
        30 => (1, 2),   // BF16
        _ => return None,
    })
}

pub fn supported(ggml_type: u32) -> bool {
    block_spec(ggml_type).is_some()
}

/// Stored byte length of a tensor with `count` elements.
pub fn tensor_byte_len(ggml_type: u32, count: usize) -> Result<usize, String> {
    let (elems, bytes) = block_spec(ggml_type).ok_or_else(|| {
        format!(
            "tensor type {} ({}) dequantization not implemented — honestly refused",
            ggml_type,
            crate::model::ggml_type_name(ggml_type)
        )
    })?;
    if count % elems != 0 {
        return Err(format!(
            "{} tensor has {count} elements, not a multiple of its {elems}-element block",
            crate::model::ggml_type_name(ggml_type)
        ));
    }
    Ok(count / elems * bytes)
}

/// ggml get_scale_min_k4: 6-bit scale/min pairs packed in 12 bytes.
fn scale_min_k4(j: usize, q: &[u8]) -> (u8, u8) {
    if j < 4 {
        (q[j] & 63, q[j + 4] & 63)
    } else {
        (
            (q[j + 4] & 0x0f) | ((q[j - 4] >> 6) << 4),
            (q[j + 4] >> 4) | ((q[j] >> 6) << 4),
        )
    }
}

/// Decode `count` elements of `ggml_type` from `bytes` to f32.
pub fn dequantize(ggml_type: u32, bytes: &[u8], count: usize) -> Result<Vec<f32>, String> {
    let need = tensor_byte_len(ggml_type, count)?;
    if bytes.len() < need {
        return Err(format!(
            "{} tensor truncated: need {need} bytes, have {}",
            crate::model::ggml_type_name(ggml_type),
            bytes.len()
        ));
    }
    let b = &bytes[..need];
    let mut out = vec![0f32; count];
    match ggml_type {
        0 => {
            for i in 0..count {
                out[i] = f32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap());
            }
        }
        1 => {
            for i in 0..count {
                out[i] = f16_at(b, i * 2);
            }
        }
        30 => {
            for i in 0..count {
                let bits = u16::from_le_bytes([b[i * 2], b[i * 2 + 1]]);
                out[i] = f32::from_bits((bits as u32) << 16);
            }
        }
        2 | 3 | 6 | 7 => {
            // Q4_0/Q4_1/Q5_0/Q5_1 share the nibble layout: low
            // nibbles are elements 0..16, high nibbles 16..32.
            // Q5 adds the 5th bit from the qh u32 (bit j for the
            // low half, bit j+16 for the high half).
            let (_, block_bytes) = block_spec(ggml_type).unwrap();
            for (blk, chunk) in b.chunks_exact(block_bytes).enumerate() {
                let d = f16_at(chunk, 0);
                let (m, qh, qs) = match ggml_type {
                    2 => (0.0, 0u32, &chunk[2..18]),
                    3 => (f16_at(chunk, 2), 0, &chunk[4..20]),
                    6 => (
                        0.0,
                        u32::from_le_bytes(chunk[2..6].try_into().unwrap()),
                        &chunk[6..22],
                    ),
                    _ => (
                        f16_at(chunk, 2),
                        u32::from_le_bytes(chunk[4..8].try_into().unwrap()),
                        &chunk[8..24],
                    ),
                };
                let base = blk * 32;
                for j in 0..16 {
                    let lo = (qs[j] & 0x0f) as i32 + (((qh >> j) & 1) as i32) * 16;
                    let hi = (qs[j] >> 4) as i32 + (((qh >> (j + 16)) & 1) as i32) * 16;
                    // _0 variants are zero-centered; _1 carry a min.
                    let (lo, hi) = if ggml_type == 2 {
                        (lo - 8, hi - 8)
                    } else if ggml_type == 6 {
                        (lo - 16, hi - 16)
                    } else {
                        (lo, hi)
                    };
                    out[base + j] = d * lo as f32 + m;
                    out[base + j + 16] = d * hi as f32 + m;
                }
            }
        }
        8 => {
            for (blk, chunk) in b.chunks_exact(34).enumerate() {
                let d = f16_at(chunk, 0);
                for j in 0..32 {
                    out[blk * 32 + j] = d * chunk[2 + j] as i8 as f32;
                }
            }
        }
        12 | 13 => {
            // Q4_K / Q5_K: 8 sub-blocks of 32 sharing qs bytes in
            // pairs (low nibbles = even sub-block, high = odd).
            // Q5_K adds a 5th bit per element from qh (2 bits per
            // pair-iteration, 4 iterations cover all 8 sub-blocks).
            let (_, block_bytes) = block_spec(ggml_type).unwrap();
            for (blk, chunk) in b.chunks_exact(block_bytes).enumerate() {
                let d = f16_at(chunk, 0);
                let dmin = f16_at(chunk, 2);
                let scales = &chunk[4..16];
                let (qh, qs): (&[u8], &[u8]) = if ggml_type == 13 {
                    (&chunk[16..48], &chunk[48..176])
                } else {
                    (&[], &chunk[16..144])
                };
                let base = blk * 256;
                let mut u1 = 1u8;
                let mut u2 = 2u8;
                for pair in 0..4 {
                    let (sc1, m1) = scale_min_k4(2 * pair, scales);
                    let (sc2, m2) = scale_min_k4(2 * pair + 1, scales);
                    let (d1, min1) = (d * sc1 as f32, dmin * m1 as f32);
                    let (d2, min2) = (d * sc2 as f32, dmin * m2 as f32);
                    for l in 0..32 {
                        let q = qs[pair * 32 + l];
                        let hi1 = if ggml_type == 13 && qh[l] & u1 != 0 { 16 } else { 0 };
                        let hi2 = if ggml_type == 13 && qh[l] & u2 != 0 { 16 } else { 0 };
                        out[base + pair * 64 + l] = d1 * ((q & 0x0f) as i32 + hi1) as f32 - min1;
                        out[base + pair * 64 + 32 + l] =
                            d2 * ((q >> 4) as i32 + hi2) as f32 - min2;
                    }
                    u1 <<= 2;
                    u2 <<= 2;
                }
            }
        }
        14 => {
            // Q6_K: two 128-element halves; ql nibbles + qh 2-bit
            // fields make 6-bit values centered at -32, scaled by
            // per-16 i8 scales and the super-block d.
            for (blk, chunk) in b.chunks_exact(210).enumerate() {
                let ql = &chunk[0..128];
                let qh = &chunk[128..192];
                let scales = &chunk[192..208];
                let d = f16_at(chunk, 208);
                let base = blk * 256;
                for half in 0..2 {
                    let ql = &ql[half * 64..half * 64 + 64];
                    let qh = &qh[half * 32..half * 32 + 32];
                    let sc = &scales[half * 8..half * 8 + 8];
                    let y = base + half * 128;
                    for l in 0..32 {
                        let is = l / 16;
                        let q1 = ((ql[l] & 0x0f) | ((qh[l] & 3) << 4)) as i32 - 32;
                        let q2 = ((ql[l + 32] & 0x0f) | (((qh[l] >> 2) & 3) << 4)) as i32 - 32;
                        let q3 = ((ql[l] >> 4) | (((qh[l] >> 4) & 3) << 4)) as i32 - 32;
                        let q4 = ((ql[l + 32] >> 4) | (((qh[l] >> 6) & 3) << 4)) as i32 - 32;
                        out[y + l] = d * sc[is] as i8 as f32 * q1 as f32;
                        out[y + l + 32] = d * sc[is + 2] as i8 as f32 * q2 as f32;
                        out[y + l + 64] = d * sc[is + 4] as i8 as f32 * q3 as f32;
                        out[y + l + 96] = d * sc[is + 6] as i8 as f32 * q4 as f32;
                    }
                }
            }
        }
        _ => unreachable!("block_spec gate above"),
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put_f16(b: &mut [u8], off: usize, bits: u16) {
        b[off..off + 2].copy_from_slice(&bits.to_le_bytes());
    }
    const HALF: u16 = 0x3800; // 0.5
    const ONE: u16 = 0x3c00;
    const TWO: u16 = 0x4000;
    const QUARTER: u16 = 0x3400;

    #[test]
    fn q8_0_known_values() {
        let mut b = vec![0u8; 34];
        put_f16(&mut b, 0, HALF);
        b[2] = 2;
        b[3] = (-4i8) as u8;
        b[33] = 127;
        let v = dequantize(8, &b, 32).unwrap();
        assert_eq!(v[0], 1.0);
        assert_eq!(v[1], -2.0);
        assert_eq!(v[31], 63.5);
    }

    #[test]
    fn q4_0_and_q4_1_known_values() {
        let mut b = vec![0u8; 18];
        put_f16(&mut b, 0, TWO); // d=2
        b[2] = 0x78; // low 8 -> 0, high 7 -> -2
        b[3] = 0xf9; // low 9 -> 2, high 15 -> 14
        let v = dequantize(2, &b, 32).unwrap();
        assert_eq!((v[0], v[16], v[1], v[17]), (0.0, -2.0, 2.0, 14.0));

        let mut b = vec![0u8; 20];
        put_f16(&mut b, 0, HALF); // d=0.5
        put_f16(&mut b, 2, ONE); // m=1
        b[4] = 0x24; // low 4 -> 3, high 2 -> 2
        let v = dequantize(3, &b, 32).unwrap();
        assert_eq!((v[0], v[16]), (3.0, 2.0));
    }

    #[test]
    fn q5_0_and_q5_1_high_bits() {
        let mut b = vec![0u8; 22];
        put_f16(&mut b, 0, ONE);
        // qh: bit0 (low elem0 +16), bit16 (high elem16 +16)
        b[2..6].copy_from_slice(&((1u32) | (1u32 << 16)).to_le_bytes());
        b[6] = 0x00; // nibbles 0 -> (16-16)=0 and (16-16)=0
        b[7] = 0x11; // nibbles 1, no high bit -> -15
        let v = dequantize(6, &b, 32).unwrap();
        assert_eq!((v[0], v[16], v[1], v[17]), (0.0, 0.0, -15.0, -15.0));

        let mut b = vec![0u8; 24];
        put_f16(&mut b, 0, HALF);
        put_f16(&mut b, 2, QUARTER);
        b[4..8].copy_from_slice(&(1u32 << 1).to_le_bytes()); // elem1 +16
        b[8 + 1] = 0x02; // low nibble 2 -> (18)*0.5+0.25
        let v = dequantize(7, &b, 32).unwrap();
        assert_eq!(v[1], 9.25);
    }

    #[test]
    fn q4_k_scales_mins_and_packing() {
        let mut b = vec![0u8; 144];
        put_f16(&mut b, 0, HALF); // d
        put_f16(&mut b, 2, QUARTER); // dmin
        // sub0: scale2 min1 ; sub1: scale1 min0
        b[4] = 2;
        b[5] = 1;
        b[8] = 1;
        b[16] = 0x43; // qs0 low3 high4
        // sub4 (elem128): scale from scales[8] low nibble=3, min 0
        b[4 + 8] = 3;
        b[16 + 64] = 0x02; // pair2 qs low2
        let v = dequantize(12, &b, 256).unwrap();
        assert_eq!(v[0], 0.5 * 2.0 * 3.0 - 0.25); // 2.75
        assert_eq!(v[32], 0.5 * 1.0 * 4.0); // 2.0
        assert_eq!(v[128], 0.5 * 3.0 * 2.0); // 3.0
        // 6-bit scale packing: sub4 scale high bits from scales[0]>>6
        let mut b2 = b.clone();
        b2[4] = 2 | (1 << 6); // sub0 scale still 2, sub4 scale += 16
        let v2 = dequantize(12, &b2, 256).unwrap();
        assert_eq!(v2[128], 0.5 * 19.0 * 2.0);
    }

    #[test]
    fn q5_k_high_bit_planes() {
        let mut b = vec![0u8; 176];
        put_f16(&mut b, 0, ONE);
        put_f16(&mut b, 2, 0); // dmin 0
        b[4] = 1; // sub0 scale1
        b[5] = 1; // sub1 scale1
        b[16] = 0b01; // qh[0] bit0 -> elem0 +16
        b[17] = 0b10; // qh[1] bit1 -> elem33 +16
        b[48] = 0x00; // qs0 nibbles 0
        b[49] = 0x10; // qs1 high nibble 1
        let v = dequantize(13, &b, 256).unwrap();
        assert_eq!(v[0], 16.0);
        assert_eq!(v[33], 17.0);
        assert_eq!(v[1], 0.0);
    }

    #[test]
    fn q6_k_known_values() {
        let mut b = vec![0u8; 210];
        b[0] = 0x58; // ql0 low8 high5
        b[128] = 0b00_01_00_10; // qh0: q1 hi2, q2 hi0, q3 hi1, q4 hi0
        b[192] = 2; // scale[0]
        b[192 + 4] = 1; // scale[4] for elem64
        put_f16(&mut b, 208, HALF);
        let v = dequantize(14, &b, 256).unwrap();
        // q1 = (8 | 2<<4)-32 = 8 ; 0.5*2*8 = 8
        assert_eq!(v[0], 8.0);
        // q3 = (5 | 1<<4)-32 = -11 ; 0.5*1*-11
        assert_eq!(v[64], -5.5);
    }

    #[test]
    fn refuses_unsupported_and_misaligned() {
        assert!(dequantize(10, &[0u8; 84], 256).is_err()); // Q2_K
        assert!(dequantize(8, &[0u8; 34], 30).is_err()); // not block multiple
        assert!(dequantize(8, &[0u8; 10], 32).is_err()); // truncated
        assert_eq!(tensor_byte_len(12, 512).unwrap(), 288);
        assert!(supported(14) && !supported(16));
    }
}
