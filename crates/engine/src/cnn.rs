//! The pieces the key networks ([`crate::keynet`], [`crate::drone`]) are
//! built from: same-padded convolutions with an ELU, and 2 x 2 max pooling,
//! over planes of pitch by time.

/// A convolution with its batch norm folded in, followed by an ELU.
pub(crate) struct Conv {
    pub out: usize,
    pub inp: usize,
    pub k: usize,
    pub bias: Vec<f32>,
    /// `out` rows of `inp * k * k`.
    pub weights: Vec<f32>,
}

/// A stack of `c` planes of `h` rows (frequency) by `w` columns (time).
pub(crate) struct Planes {
    pub c: usize,
    pub h: usize,
    pub w: usize,
    pub data: Vec<f32>,
}

impl Conv {
    /// Zero-padded ("same") convolution, bias and ELU. Each output row is a
    /// matrix product of the weights with that row's input patches; the
    /// rows are shared out between threads.
    pub fn apply(&self, x: &Planes) -> Planes {
        assert_eq!(x.c, self.inp);
        let (h, w, k, pad) = (x.h, x.w, self.k, self.k / 2);
        let depth = self.inp * k * k;
        let mut out = vec![0.0f32; self.out * h * w];
        let threads = crate::background::threads(
            std::thread::available_parallelism()
                .map_or(1, |n| n.get() / 2)
                .clamp(1, 4),
        )
        .min(h);
        // Background analysis keeps its helpers at its own low priority.
        let low = crate::background::is_low();
        let target = SendPtr(out.as_mut_ptr());
        std::thread::scope(|scope| {
            for part in 0..threads {
                let target = &target;
                scope.spawn(move || {
                    if low {
                        crate::background::lower_priority();
                    }
                    let mut patches = vec![0.0f32; depth * w];
                    for row in (part..h).step_by(threads) {
                        for ci in 0..self.inp {
                            let plane = &x.data[ci * h * w..(ci + 1) * h * w];
                            for dy in 0..k {
                                let src = row as isize + dy as isize - pad as isize;
                                for dx in 0..k {
                                    let r = (ci * k + dy) * k + dx;
                                    let dst = &mut patches[r * w..(r + 1) * w];
                                    if !(0..h as isize).contains(&src) {
                                        dst.fill(0.0);
                                        continue;
                                    }
                                    let line = &plane[src as usize * w..(src as usize + 1) * w];
                                    let shift = dx as isize - pad as isize;
                                    for (t, d) in dst.iter_mut().enumerate() {
                                        let s = t as isize + shift;
                                        *d = if (0..w as isize).contains(&s) {
                                            line[s as usize]
                                        } else {
                                            0.0
                                        };
                                    }
                                }
                            }
                        }
                        // SAFETY: each thread writes only its own rows (`row`)
                        // of every output plane, so the writes never overlap,
                        // and `out` outlives the scope.
                        unsafe {
                            matrixmultiply::sgemm(
                                self.out,
                                depth,
                                w,
                                1.0,
                                self.weights.as_ptr(),
                                depth as isize,
                                1,
                                patches.as_ptr(),
                                w as isize,
                                1,
                                0.0,
                                target.0.add(row * w),
                                (h * w) as isize,
                                1,
                            );
                        }
                    }
                });
            }
        });
        for (o, plane) in out.chunks_exact_mut(h * w).enumerate() {
            let b = self.bias[o];
            for v in plane {
                let y = *v + b;
                *v = if y > 0.0 { y } else { y.exp_m1() };
            }
        }
        Planes {
            c: self.out,
            h,
            w,
            data: out,
        }
    }
}

struct SendPtr(*mut f32);
// SAFETY: see `Conv::apply`; threads write disjoint parts through it.
unsafe impl Sync for SendPtr {}

/// 2 x 2 max pooling, dropping an odd last row or column.
pub(crate) fn max_pool(x: &Planes) -> Planes {
    let (h, w) = (x.h / 2, x.w / 2);
    let mut data = Vec::with_capacity(x.c * h * w);
    for c in 0..x.c {
        let plane = &x.data[c * x.h * x.w..];
        for r in 0..h {
            for t in 0..w {
                let at = |rr: usize, tt: usize| plane[rr * x.w + tt];
                let (r2, t2) = (r * 2, t * 2);
                data.push(
                    at(r2, t2)
                        .max(at(r2, t2 + 1))
                        .max(at(r2 + 1, t2))
                        .max(at(r2 + 1, t2 + 1)),
                );
            }
        }
    }
    Planes { c: x.c, h, w, data }
}
