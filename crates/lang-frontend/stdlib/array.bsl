namespace std;

export array_sum;
export array_min;
export array_max;
export array_contains;
export array_index_of;
export array_reverse;
export array_sorted_ascending;
export array_sorted_descending;

// Free functions over arrays. Arrays keep value semantics, so every function
// returns a new array and leaves the argument unchanged.

// Returns the sum of all elements. An empty array returns 0.
// Overflow wraps like native integer addition.
fn array_sum(values: Array<Int>) -> Int {
    let total = 0;
    let index = 0;
    while index < values.len() {
        total = total + values[index];
        index = index + 1;
    };
    return total;
}

// Returns the smallest element. An empty array returns 0.
fn array_min(values: Array<Int>) -> Int {
    if values.len() == 0 {
        return 0;
    };
    let best = values[0];
    let index = 1;
    while index < values.len() {
        if values[index] < best {
            best = values[index];
        };
        index = index + 1;
    };
    return best;
}

// Returns the largest element. An empty array returns 0.
fn array_max(values: Array<Int>) -> Int {
    if values.len() == 0 {
        return 0;
    };
    let best = values[0];
    let index = 1;
    while index < values.len() {
        if values[index] > best {
            best = values[index];
        };
        index = index + 1;
    };
    return best;
}

// Returns the first index of `target`, or -1 when no element compares equal.
// Element types must support `==`.
fn array_index_of<T>(values: Array<T>, target: T) -> Int {
    let index = 0;
    while index < values.len() {
        if values[index] == target {
            return index;
        };
        index = index + 1;
    };
    return -1;
}

// Returns true when some element compares equal to `target`.
// Element types must support `==`.
fn array_contains<T>(values: Array<T>, target: T) -> Bool {
    return array_index_of::<T>(values, target) >= 0;
}

// Returns a new array with the elements in reverse order.
fn array_reverse(values: Array<Int>) -> Array<Int> {
    let result: Array<Int> = [];
    let index = values.len();
    while index > 0 {
        index = index - 1;
        result = result.push(values[index]);
    };
    return result;
}

// Returns a new array sorted from smallest to largest.
fn array_sorted_ascending(values: Array<Int>) -> Array<Int> {
    let result = values;
    let length = result.len();
    let index = 0;
    while index < length {
        let smallest = index;
        let scan = index + 1;
        while scan < length {
            if result[scan] < result[smallest] {
                smallest = scan;
            };
            scan = scan + 1;
        };
        if smallest != index {
            let held = result[index];
            result[index] = result[smallest];
            result[smallest] = held;
        };
        index = index + 1;
    };
    return result;
}

// Returns a new array sorted from largest to smallest.
fn array_sorted_descending(values: Array<Int>) -> Array<Int> {
    return array_reverse(array_sorted_ascending(values));
}
