namespace probe;

use std.exe;

struct ProbeNode { value: Int }

impl ProbeNode {
    fn descend(self, n: Int) -> Int {
        if n <= 0 { return self.value; };
        return self.value + self.descend(n - 1);
    }
    fn triangular(n: Int) -> Int {
        if n <= 0 { return 0; };
        return n + ProbeNode::triangular(n - 1);
    }
    fn add_level(self, n: Int) -> ProbeNode {
        if n <= 0 { return self; };
        let next = ProbeNode { value: self.value + 1 };
        return next.add_level(n - 1);
    }
}

trait ProbeFact {
    fn factorial(self, n: Int) -> Int;
}

impl ProbeFact for Int {
    fn factorial(self, n: Int) -> Int {
        if n <= 1 { return self; };
        return n * self.factorial(n - 1);
    }
}

fn factorial(n: Int) -> Int {
    if n <= 1 { return 1; };
    return n * factorial(n - 1);
}

fn parity_even(n: Int) -> Bool {
    if n == 0 { return true; };
    return parity_odd(n - 1);
}

fn parity_odd(n: Int) -> Bool {
    if n == 0 { return false; };
    return parity_even(n - 1);
}

fn depth_probe(n: Int) -> Int {
    if n <= 0 { return 0; };
    return 1 + depth_probe(n - 1);
}

fn first_value<T>(n: Int, value: T) -> T {
    if n <= 0 { return value; };
    return first_value::<T>(n - 1, value);
}

fn build_values(n: Int) -> Array<Int> {
    if n <= 0 {
        let empty: Array<Int> = [];
        return empty;
    };
    let tail = build_values(n - 1);
    return tail.push(n);
}

fn execute_marker(n: Int) -> Int {
    let total = ProbeNode::triangular(n);
    set_global_score("recursion_execute_marker", total);
    return total;
}

fn main() {
    raw {
        scoreboard objectives add bsc.probe dummy;
    };
    let fact_value = factorial(5);
    set_global_score("recursion_direct", fact_value);
    let parity_hits = 0;
    if parity_even(10) { parity_hits = parity_hits + 1; };
    if parity_odd(9) { parity_hits = parity_hits + 1; };
    if !parity_even(9) { parity_hits = parity_hits + 1; };
    set_global_score("recursion_mutual", parity_hits);
    let node = ProbeNode { value: 2 };
    let method_value = node.descend(4);
    set_global_score("recursion_method", method_value);
    let associated_value = ProbeNode::triangular(5);
    set_global_score("recursion_associated", associated_value);
    let trait_value = 5.factorial(4);
    set_global_score("recursion_trait", trait_value);
    let generic_hits = 0;
    let generic_node = first_value::<ProbeNode>(3, ProbeNode { value: 7 });
    if generic_node.value == 7 { generic_hits = generic_hits + 1; };
    let generic_flag = first_value::<Bool>(2, true);
    if generic_flag { generic_hits = generic_hits + 1; };
    let generic_int = first_value::<Int>(4, 9);
    if generic_int == 9 { generic_hits = generic_hits + 1; };
    set_global_score("recursion_generic", generic_hits);
    let depth_value = depth_probe(62);
    set_global_score("recursion_depth", depth_value);
    let values = build_values(4);
    let array_score = 0;
    if values.len() == 4 { array_score = array_score + 10; };
    if values[3] == 4 { array_score = array_score + 4; };
    if values[0] == 1 { array_score = array_score + 1; };
    set_global_score("recursion_array", array_score);
    let nested = node.add_level(3);
    set_global_score("recursion_struct", nested.value);
    execute in "minecraft:overworld" {
        execute_marker(4);
    };
    raw {
        execute store result score #recursion_direct bsc.probe run scoreboard players get #__bs_global bs.probe.g.recursion_direct;
        execute store result score #recursion_mutual bsc.probe run scoreboard players get #__bs_global bs.probe.g.recursion_mutual;
        execute store result score #recursion_method bsc.probe run scoreboard players get #__bs_global bs.probe.g.recursion_method;
        execute store result score #recursion_associated bsc.probe run scoreboard players get #__bs_global bs.probe.g.recursion_associated;
        execute store result score #recursion_trait bsc.probe run scoreboard players get #__bs_global bs.probe.g.recursion_trait;
        execute store result score #recursion_generic bsc.probe run scoreboard players get #__bs_global bs.probe.g.recursion_generic;
        execute store result score #recursion_depth bsc.probe run scoreboard players get #__bs_global bs.probe.g.recursion_depth;
        execute store result score #recursion_array bsc.probe run scoreboard players get #__bs_global bs.probe.g.recursion_array;
        execute store result score #recursion_struct bsc.probe run scoreboard players get #__bs_global bs.probe.g.recursion_struct;
        execute store result score #recursion_execute bsc.probe run scoreboard players get #__bs_global bs.probe.g.recursion_execute_marker;
    };
}
