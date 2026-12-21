namespace std;

export translate_impl;

fn translate_impl(x: const Int, y: const Int, z: const Int) {
    __bs_intrinsic_translate(x, y, z);
}
