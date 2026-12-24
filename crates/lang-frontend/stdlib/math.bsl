namespace std;

export abs;
export min;
export max;
export clamp;
export sign;
export gcd;
export pow;
export isqrt;

// All functions operate on runtime `Int` values. Arithmetic follows the
// compiler's 32-bit scoreboard semantics, including wrapping overflow.
// Native `/` and `%` already use floor division and floor remainder, so no
// separate floor helpers are provided.

fn abs(value: Int) -> Int {
    if value < 0 {
        return 0 - value;
    } else {
        return value;
    };
}

fn min(left: Int, right: Int) -> Int {
    if left < right {
        return left;
    } else {
        return right;
    };
}

fn max(left: Int, right: Int) -> Int {
    if left > right {
        return left;
    } else {
        return right;
    };
}

// Returns `value` limited to the range `low` through `high`.
// The caller must pass `low <= high`.
fn clamp(value: Int, low: Int, high: Int) -> Int {
    let result = min(value, high);
    return max(result, low);
}

fn sign(value: Int) -> Int {
    if value < 0 {
        return -1;
    } else {
        if value > 0 {
            return 1;
        } else {
            return 0;
        };
    };
}

// Raises `base` to a non-negative `exponent`. A negative exponent returns 0.
// Overflow wraps like native integer multiplication.
fn pow(base: Int, exponent: Int) -> Int {
    if exponent < 0 {
        return 0;
    };
    let result = 1;
    let factor = base;
    let remaining = exponent;
    while remaining > 0 {
        if remaining % 2 == 1 {
            result = result * factor;
        };
        remaining = remaining / 2;
        if remaining > 0 {
            factor = factor * factor;
        };
    };
    return result;
}

// Returns the floor of the non-negative square root of `value`.
// Negative input returns 0.
fn isqrt(value: Int) -> Int {
    if value <= 0 {
        return 0;
    };
    let low = 0;
    let high = 46341;
    while low + 1 < high {
        let middle = (low + high) / 2;
        if middle <= value / middle {
            low = middle;
        } else {
            high = middle;
        };
    };
    return low;
}

// Returns the greatest common divisor of the absolute values of `left` and
// `right`. Both zero returns 0. Values whose absolute value is not
// representable as a 32-bit score are undefined.
fn gcd(left: Int, right: Int) -> Int {
    let a = abs(left);
    let b = abs(right);
    while b != 0 {
        let next = a % b;
        a = b;
        b = next;
    };
    return a;
}
