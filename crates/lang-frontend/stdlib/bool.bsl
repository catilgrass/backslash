// Compiler-owned canonical declaration for the built-in `Bool` type.
//
// The compiler treats `Bool` as a built-in unit enum whose identity,
// discriminants, and literals cannot be replaced by standard-library modules.
// This source file records the canonical declaration for tooling and
// documentation; `Bool` remains available without imports and under `--no-std`.
namespace std;

export Bool;

enum Bool {
    False = 0,
    True = 1,
}
