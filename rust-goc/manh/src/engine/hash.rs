//! SHA-256, để kiểm tệp tải về.
pub fn sha256(b: &[u8]) -> [u8; 32] {
    // Hằng số là phần lẻ của căn bậc hai và bậc ba các số nguyên tố đầu tiên, tính bằng số nguyên cho chính xác.
    let primes = (2u32..).filter(|n| (2..*n).take_while(|d| d * d <= *n).all(|d| n % d != 0));
    let root = |n: u32, k: u32| { let (mut lo, mut hi) = (0u128, 1u128 << 37); while hi - lo > 1 { let m = (lo + hi) / 2; if m.pow(k) <= (n as u128) << (32 * k) { lo = m } else { hi = m } } lo as u32 };
    let k: Vec<u32> = primes.clone().take(64).map(|p| root(p, 3)).collect();
    let mut h: Vec<u32> = primes.take(8).map(|p| root(p, 2)).collect();
    let cut = b.len() / 64 * 64;
    let mut end = b[cut..].to_vec();
    end.push(0x80);
    while end.len() % 64 != 56 { end.push(0) }
    end.extend((b.len() as u64 * 8).to_be_bytes());
    for c in b[..cut].chunks_exact(64).chain(end.chunks_exact(64)) {
        let mut w = [0u32; 64];
        for (w, c) in w.iter_mut().zip(c.chunks_exact(4)) { *w = u32::from_be_bytes([c[0], c[1], c[2], c[3]]) }
        for i in 16..64 {
            let (a, b) = (w[i - 15], w[i - 2]);
            w[i] = w[i - 16].wrapping_add(a.rotate_right(7) ^ a.rotate_right(18) ^ a >> 3).wrapping_add(w[i - 7]).wrapping_add(b.rotate_right(17) ^ b.rotate_right(19) ^ b >> 10);
        }
        let mut v = [0u32; 8];
        v.copy_from_slice(&h);
        for i in 0..64 {
            let [a, b, c, _, e, f, g, x] = v;
            let t = x.wrapping_add(e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25)).wrapping_add(e & f ^ !e & g).wrapping_add(k[i]).wrapping_add(w[i]);
            let u = (a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22)).wrapping_add(a & b ^ a & c ^ b & c);
            v.rotate_right(1);
            v[4] = v[4].wrapping_add(t);
            v[0] = t.wrapping_add(u);
        }
        for (h, v) in h.iter_mut().zip(v) { *h = h.wrapping_add(v) }
    }
    let mut o = [0; 32];
    for (o, h) in o.chunks_exact_mut(4).zip(h) { o.copy_from_slice(&h.to_be_bytes()) }
    o
}
