use crate::codec::{u32at, u64at};
use crate::data::BITMAP;

#[inline(always)]
fn rank_u64(data: &[u8], cp_base: usize, words_base: usize, word_idx: usize, bit: u32) -> usize {
    let cp = word_idx >> 4;
    let mut acc = u32at(data, cp_base + cp * 4);
    let start = cp << 4;
    for j in start..word_idx {
        acc += u64at(data, words_base + j * 8).count_ones() as usize;
    }
    let mask = (1u64 << bit) - 1;
    acc + (u64at(data, words_base + word_idx * 8) & mask).count_ones() as usize
}

#[inline(always)]
pub fn cep_exists(cep: usize) -> bool {
    let l0_count = u32at(BITMAP, 0);
    let l1_count = u32at(BITMAP, 4);
    let r0_count = u32at(BITMAP, 8);
    let r1_count = u32at(BITMAP, 12);

    let r0_base = 20;
    let r1_base = r0_base + r0_count * 4;
    let l0_base = r1_base + r1_count * 4;
    let l1_base = l0_base + l0_count * 8;
    let l2_base = l1_base + l1_count * 8;

    let b2 = (cep & 7) as u8;
    let g1 = cep >> 3;
    let b1 = (g1 & 63) as u32;
    let g0 = g1 >> 6;
    let b0 = (g0 & 63) as u32;
    let w0 = g0 >> 6;

    if w0 >= l0_count || (u64at(BITMAP, l0_base + w0 * 8) & (1u64 << b0)) == 0 {
        return false;
    }
    let l1_idx = rank_u64(BITMAP, r0_base, l0_base, w0, b0);
    if (u64at(BITMAP, l1_base + l1_idx * 8) & (1u64 << b1)) == 0 {
        return false;
    }
    let l2_idx = rank_u64(BITMAP, r1_base, l1_base, l1_idx, b1);
    (BITMAP[l2_base + l2_idx] & (1u8 << b2)) != 0
}
