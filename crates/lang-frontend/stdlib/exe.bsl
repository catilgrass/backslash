namespace std;

#if BACKEND_1_20_1
use std.compat1201;
#else
use std.compat_preview;
#endif

export translate;

fn translate(x: const Int, y: const Int, z: const Int) {
    translate_impl(x, y, z);
}
