//! What the compiler makes of plain sums, where it once made something else.

#![allow(clippy::indexing_slicing)]

/// LLVM lost the upper half of a pair of numbers that was kept over a call (llvm/llvm-project 240874), and y came out as 0. The
/// flag in `.cargo/config.toml` prevents it. Shows the fault only in an optimised build: `cargo test --release -p frato-geom`.
/// After the program in rust-lang/rust 166733.
#[cfg(target_arch = "x86_64")]
#[test]
fn both_halves_of_a_pair_outlive_a_call() {
    use std::hint::black_box;

    /// Keeps none of the registers for its caller, so that all of them have to be put away.
    #[inline(never)]
    extern "sysv64" fn call() {
        black_box(());
    }

    type Way = ([f64; 3], [f64; 3]);

    /// Each branch and each place is needed for the fault.
    #[inline(never)]
    fn ways(is_short: bool, start: [f64; 3], end: [f64; 3], out: &mut [Way; 16]) {
        let (mut count, mut at) = (0, start);
        let mut go = |to: [f64; 3]| {
            if (at[0] - to[0]) + (at[1] - to[1]) + (at[2] - to[2]) != 0.0 {
                if count == 0 {
                    call();
                }
                out[count] = (at, to);
                count += 1;
                at = to;
            }
        };
        let [x, y, low] = end;
        go([x, y, 0.0]);
        if is_short {
            go(end);
            go([x, y, 5.0]);
            return;
        }
        let mut z = 0.0;
        while z > low {
            z -= 5.0;
            go([x, y, z]);
            if z <= low {
                break;
            }
            go([x, y, 0.0]);
        }
        go([x, y, 5.0]);
    }

    let mut out = [([0.0; 3], [0.0; 3]); 16];
    let (start, end) = ([90.0, 16.0, 10.0], [90.0, 16.0, -25.0]);
    ways(black_box(false), black_box(start), black_box(end), &mut out);
    assert_eq!(out[1], ([90.0, 16.0, 0.0], [90.0, 16.0, -5.0]));
}
