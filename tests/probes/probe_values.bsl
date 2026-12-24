namespace probe;
use std.exe;
use std.position;
use std.math;
use std.array;
use std.time;
use std.query;

enum ProbeColor { Red, Green = 5, Blue }

struct ProbePoint {
    x: Int,
    y: Int,
}

impl ProbePoint {
    fn origin() -> ProbePoint {
        return ProbePoint { x: 0, y: 0 };
    }
    fn shifted(self, dx: Int, dy: Int) -> ProbePoint {
        self.x = self.x + dx;
        self.y = self.y + dy;
        return self;
    }
    fn touch(self) {
        self.x = self.x + 1;
        set_global_score("method_touch_marker", self.x);
    }
}

impl ProbeColor {
    fn base() -> ProbeColor {
        return ProbeColor::Red;
    }
    fn code(self) -> Int {
        return self as Int;
    }
}

struct ProbePair {
    left: ProbePoint,
    right: ProbePoint,
    aligned: Bool,
}

struct ProbeBag {
    points: Array<ProbePoint>,
    tags: Array<Int>,
}

struct ProbeTree {
    children: Array<ProbeTree>,
    value: Int,
}

const COMPILE_POINT = ProbePoint { x: 3, y: 4 };
const COMPILE_POINTS: Array<ProbePoint> = [ProbePoint { x: 1, y: 2 }, COMPILE_POINT];
const COMPILE_VALUES: Array<Int> = [1, 2, 3];
const COMPILE_JOINED: Array<Int> = COMPILE_VALUES.push(4).remove(1).concat([5]);
const COMPILE_TREE: ProbeTree = ProbeTree { children: [ProbeTree { children: [], value: 2 }], value: 9 };
const COMPILE_SAME: Bool = COMPILE_TREE == ProbeTree { children: [ProbeTree { children: [], value: 2 }], value: 9 };
const COMPILE_TOTAL: Int = COMPILE_POINT.x + COMPILE_POINTS[1].y + COMPILE_JOINED.len() + COMPILE_TREE.children[0].value;

fn identity_value(n: Int) -> Int {
    return n;
}

fn enum_probe_value() -> Int {
    let color = ProbeColor::Blue;
    let tuned = identity_value(5) as ProbeColor;
    let numeric = color as Int;
    let computed = 0;
    if tuned == ProbeColor::Green && color > ProbeColor::Red {
        computed = numeric + 3;
    };
    return computed;
}

fn struct_probe_value() -> Int {
    let p = ProbePoint { x: 3, y: 4 };
    let q = p;
    q.x = 10;
    let pair = ProbePair { left: p, right: q, aligned: true };
    pair.right.y = p.x + 1;
    let pair_copy = pair;
    pair_copy.left.x = 9;
    let copy = ProbePoint { x: 0, y: 0 };
    copy = pair.left;
    copy.x = 7;
    let same = pair == ProbePair { left: p, right: q, aligned: true };
    let different = pair != pair_copy;
    let copy_ok = copy != pair.left && pair.left == p && pair_copy.left.x == 9;
    let replacement = ProbePoint { x: 5, y: 6 };
    pair.left = replacement;
    let replaced = pair.left == replacement && pair.left != p;
    let result = 0;
    if same && different && copy_ok && replaced && pair.left.x == 5 && pair.right.x == 10 && pair.right.y == 4 && copy.x == 7 {
        result = p.x * 10 + p.y + q.x + pair.right.y + copy.x + pair_copy.left.x + replacement.y;
    };
    return result;
}

fn bool_probe_value() -> Int {
    let x = 2;
    let flag = x < 5 && !(x == 0);
    let result = 0;
    if flag { result = 40; };
    let count = 0;
    let keep = true;
    while keep && count < 3 {
        count = count + 1;
        if count == 3 { keep = false; };
    };
    return result + count;
}

fn array_probe_value() -> Int {
    let values = [3, 1, 4, 1, 5];
    let pushed = values.push(9);
    let removed = pushed.remove(2);
    let joined = removed.concat([7, 8]);
    let edited = joined;
    edited[0] = 10;
    edited[5] = 70;
    let len = edited.len();
    let equal = edited == [10, 1, 1, 5, 9, 70, 8];
    let changed = edited != joined;
    let sum = 0;
    let i = 0;
    while i < len {
        sum = sum + edited[i];
        i = i + 1;
    };
    let grid = [[1, 2], [3, 4, 5]];
    let cell = grid[1][2];
    let row = grid[0];
    let row_len = row.len();
    let empty: Array<Int> = [];
    let head = ProbePoint { x: 1, y: 2 };
    let tail = ProbePoint { x: 3, y: 4 };
    let bag = ProbeBag { points: [head, tail], tags: [5, 6] };
    let copy = bag;
    let replacement = ProbePoint { x: 30, y: 40 };
    copy.points[1] = replacement;
    copy.tags[0] = 55;
    let first_x = copy.points[0].x;
    let changed_x = copy.points[1].x;
    let tag_zero = copy.tags[0];
    let original_ok = bag.points[1].x == 3 && bag.tags[0] == 5;
    let same = bag == ProbeBag { points: [head, tail], tags: [5, 6] };
    let different = copy != bag;
    let extra = bag.points.push(replacement);
    let extra_ok = extra.len() == 3 && extra[2].y == 40;
    let result = 0;
    if equal && changed && len == 7 && sum == 104 && cell == 5 && row_len == 2 && empty.len() == 0 && original_ok && same && different && extra_ok && first_x == 1 && changed_x == 30 && tag_zero == 55 {
        result = len * 100 + sum;
    };
    return result;
}

fn tree_probe_value() -> Int {
    let leaf = ProbeTree { children: [], value: 2 };
    let middle = ProbeTree { children: [leaf], value: 5 };
    let root = ProbeTree { children: [middle, leaf], value: 9 };
    let copy = root;
    copy.children[0] = ProbeTree { children: [], value: 7 };
    let same = root == ProbeTree { children: [middle, leaf], value: 9 };
    let different = copy != root;
    let deep = root == ProbeTree { children: [ProbeTree { children: [leaf], value: 6 }, leaf], value: 9 };
    let first = root.children[0];
    let grand = first.children[0];
    let count = root.children.len();
    let unchanged = first.value == 5 && grand.value == 2 && root.children[1].value == 2;
    let result = 0;
    if same && different && !deep && unchanged && count == 2 {
        result = root.value * 10 + first.value + grand.value + copy.children[0].value;
    };
    return result;
}

fn side_effect_probe_value(n: Int) -> Int {
    set_global_score("side_effect_marker", n);
    let acc = 0;
    let i = 0;
    while i < n {
        i = i + 1;
        if i == 3 {
            return acc + 10;
        };
        acc = acc + i;
    };
    return acc;
}

fn void_probe(mode: Int) {
    if mode == 1 {
        set_global_score("void_branch_marker", 1);
        return;
    };
    set_global_score("void_branch_marker", 2);
}

fn point_shift_probe(p: ProbePoint, dx: Int, dy: Int) -> ProbePoint {
    p.x = p.x + dx;
    p.y = p.y + dy;
    return p;
}

fn point_shift_template_probe(p: ProbePoint, dx: const Int) -> ProbePoint {
    return ProbePoint { x: p.x + dx, y: p.y };
}

fn sum_array_probe(values: Array<Int>) -> Int {
    let total = 0;
    let i = 0;
    while i < values.len() {
        total = total + values[i];
        i = i + 1;
    };
    return total;
}

fn append_array_probe(values: Array<Int>, extra: Int) -> Array<Int> {
    return values.push(extra);
}

fn bool_probe(flag: Bool, threshold: Int) -> Bool {
    return !flag && threshold > 2;
}

fn tree_bump_probe(node: ProbeTree) -> ProbeTree {
    node.value = node.value + 1;
    return node;
}

fn method_probe_value() -> Int {
    let original = ProbePoint { x: 1, y: 2 };
    let moved = original.shifted(2, 3);
    let chained = ProbePoint::origin().shifted(4, 5).shifted(1, 1);
    let explicit = ProbePoint::shifted(original, 10, 0);
    let copy = original;
    copy.touch();
    let reduced = moved.shifted(-1, -1);
    let copies_ok = original.x == 1 && original.y == 2 && copy.x == 1 && moved.x == 3 && moved.y == 5 && explicit.x == 11 && explicit.y == 2 && reduced.x == 2 && reduced.y == 4;
    let color = ProbeColor::base();
    let color_code = color.code();
    let color_ok = color == ProbeColor::Red && color_code == 0 && ProbeColor::Blue.code() == 6;
    let result = 0;
    if copies_ok && color_ok && chained.x == 5 && chained.y == 6 {
        result = original.x * 10 + moved.x + moved.y * 10 + chained.x + chained.y * 10 + explicit.x + copy.x + reduced.y + color_code;
    };
    return result;
}

fn position_probe_value() -> Int {
    let here = position();
    let x = position_int("x");
    let y = position_int("y");
    let z = position_int("z");
    if here.x == x && here.y == y && here.z == z {
        return 1;
    };
    return 0;
}

struct ProbeBox<T> {
    value: T,
}

impl<T> ProbeBox<T> {
    fn wrap(value: T) -> ProbeBox<T> {
        return ProbeBox { value: value };
    }
    fn get(self) -> T {
        return self.value;
    }
}

impl ProbeBox<Int> {
    fn doubled(self) -> ProbeBox<Int> {
        return ProbeBox { value: self.value * 2 };
    }
    fn map<U>(self, value: U) -> ProbeBox<U> {
        return ProbeBox { value: value };
    }
}

fn generic_identity<T>(value: T) -> T {
    return value;
}

fn generic_probe_value() -> Int {
    let boxed: ProbeBox<Int> = ProbeBox::wrap(4);
    let doubled = boxed.doubled();
    let mapped = boxed.map(true);
    let identity = generic_identity(3);
    let explicit = generic_identity::<Bool>(true);
    let result = 0;
    if doubled.get() == 8 && mapped.get() && identity == 3 && explicit {
        result = 1;
    };
    return result;
}

trait ProbeShow {
    type Output;
    fn show(self) -> Self::Output;
    fn doubled(self) -> Self::Output {
        return self.show() + self.show();
    }
}

trait ProbeLabel: ProbeShow {
    fn label(self) -> Int;
}

trait ProbeFactory {
    fn build(value: Int) -> Self;
}

trait ProbeScale {
    fn scale(self) -> Int;
}

impl ProbeShow for ProbePoint {
    type Output = Int;
    fn show(self) -> Self::Output {
        return self.x + self.y;
    }
}

impl ProbeLabel for ProbePoint {
    fn label(self) -> Int {
        return self.show() + 100;
    }
}

impl ProbeFactory for ProbePoint {
    fn build(value: Int) -> Self {
        return ProbePoint { x: value, y: value + 1 };
    }
}

impl ProbeScale for Int {
    fn scale(self) -> Int {
        return self * 3;
    }
}

fn probe_show_via_bound<T: ProbeShow>(value: T) -> T::Output {
    return value.show();
}

fn trait_probe_value() -> Int {
    let p = ProbePoint { x: 2, y: 3 };
    let shown = p.show();
    let doubled = p.doubled();
    let label = p.label();
    let built = ProbePoint::build(4);
    let n = 5;
    let scaled = n.scale();
    let via = probe_show_via_bound(p);
    let result = 0;
    if shown == 5 && doubled == 10 && label == 105 && built.x == 4 && built.y == 5 && scaled == 15 && via == 5 {
        result = shown + doubled + label + built.x + built.y + scaled + via;
    };
    return result;
}

fn unified_probe_value() -> Int {
    let early = side_effect_probe_value(5);
    void_probe(1);
    let point = ProbePoint { x: 2, y: 3 };
    let shifted = point_shift_probe(point, 4, 5);
    let shifted_more = point_shift_template_probe(shifted, 1);
    let struct_ok = point.x == 2 && point.y == 3 && shifted.x == 6 && shifted.y == 8 && shifted_more.x == 7 && shifted_more.y == 8;
    let base: Array<Int> = [1, 2, 3];
    let extended = append_array_probe(base, 4);
    let total = sum_array_probe(extended);
    let array_ok = base.len() == 3 && base[2] == 3 && extended.len() == 4 && extended[3] == 4 && total == 10;
    let leaf = ProbeTree { children: [], value: 2 };
    let root = ProbeTree { children: [leaf, leaf], value: 5 };
    let bumped = tree_bump_probe(root);
    let tree_ok = root.value == 5 && root.children[0].value == 2 && bumped.value == 6 && bumped.children.len() == 2;
    let bool_ok = bool_probe(false, 3) && !bool_probe(true, 5);
    let result = 0;
    if early == 13 && struct_ok && array_ok && tree_ok && bool_ok {
        result = early * 10 + shifted_more.x + total * 10 + bumped.value;
    };
    return result;
}

fn stdlib_probe_value() -> Int {
    let numbers: Array<Int> = [3, -1, 4, 1, 5, -1];
    let ordered = array_sorted_ascending(numbers);
    let descending = array_sorted_descending(numbers);
    let reversed = array_reverse(numbers);
    let points: Array<ProbePoint> = [ProbePoint { x: 1, y: 2 }, ProbePoint { x: 3, y: 4 }];
    let flags: Array<Bool> = [true, false];
    let array_ok = array_sum(numbers) == 11
        && array_min(numbers) == -1
        && array_max(numbers) == 5
        && array_index_of(numbers, 4) == 2
        && array_index_of(numbers, 9) == -1
        && array_contains(numbers, 5)
        && !array_contains(numbers, 7)
        && array_contains(flags, false)
        && array_index_of(flags, true) == 0
        && array_index_of(points, ProbePoint { x: 3, y: 4 }) == 1
        && ordered == [-1, -1, 1, 3, 4, 5]
        && descending == [5, 4, 3, 1, -1, -1]
        && reversed == [-1, 5, 1, 4, -1, 3]
        && numbers == [3, -1, 4, 1, 5, -1];
    let math_ok = abs(-7) == 7
        && abs(3) == 3
        && min(2, 9) == 2
        && max(2, 9) == 9
        && clamp(12, 0, 10) == 10
        && clamp(-3, 0, 10) == 0
        && clamp(5, 0, 10) == 5
        && sign(-9) == -1
        && sign(0) == 0
        && sign(9) == 1
        && gcd(12, 18) == 6
        && gcd(-12, 18) == 6
        && gcd(0, 0) == 0
        && pow(2, 10) == 1024
        && pow(5, 0) == 1
        && pow(2, -3) == 0
        && isqrt(0) == 0
        && isqrt(1) == 1
        && isqrt(1000) == 31
        && isqrt(2147483647) == 46340;
    if array_ok && math_ok {
        return 67421;
    };
    return 0;
}

fn phase2_probe_value() -> Int {
    let origin = Vector3 { x: 2, y: -3, z: 5 };
    let other = Vector3 { x: -4, y: 6, z: 1 };
    let added = origin.add(other);
    let subtracted = origin.sub(other);
    let scaled = Vector3 { x: 1, y: -2, z: 3 }.scale(4);
    let vector_ok = added == Vector3 { x: -2, y: 3, z: 6 }
        && subtracted == Vector3 { x: 6, y: -9, z: 4 }
        && scaled == Vector3 { x: 4, y: -8, z: 12 }
        && origin.distance_squared(other) == 133
        && origin.manhattan_distance(other) == 19;
    let start = game_time();
    let deadline = deadline_after(0);
    let time_ok = TICK == 1
        && SECOND == 20
        && MINUTE == 1200
        && HOUR == 72000
        && DAY_CYCLE == 24000
        && elapsed_since(start) >= 0
        && has_elapsed(start, 0)
        && deadline_reached(deadline)
        && !deadline_reached(deadline + 1000000);
    raw {
        summon minecraft:marker 0 101 0 {Tags:["bsc-stdlib-marker"]};
    };
    let found = exists(select(@e, p => p.tag == "bsc-stdlib-marker"));
    raw {
        kill @e[type=minecraft:marker,tag=bsc-stdlib-marker];
    };
    let missing = exists(select(@e, p => p.tag == "bsc-stdlib-marker"));
    if vector_ok && time_ok && found && !missing {
        return 44213;
    };
    return 0;
}

fn main() {
    raw {
        scoreboard objectives add bsc.probe dummy;
        scoreboard players set #marker_found bsc.probe 0;
        scoreboard players set #marker_removed bsc.probe 0;
        data modify storage bsc:probe value set value {int: 7, flag: 1b, text: "hello", nested: {a: 1, b: [10, 20, 30]}, list: {head: {value: 11, next: {value: 22, next: {value: 33, next: {}}}}}};
        data modify storage bsc:probe copy set from storage bsc:probe value;
        data modify storage bsc:probe copy.nested.b[1] set value 99;
        execute store result score #copy_read bsc.probe run data get storage bsc:probe copy.nested.b[1];
        execute store result score #source_index bsc.probe run data get storage bsc:probe value.nested.b[1];
        data modify storage bsc:probe cursor set from storage bsc:probe copy.list.head;
        data modify storage bsc:probe cursor set from storage bsc:probe cursor.next;
        execute store result score #walk_value bsc.probe run data get storage bsc:probe cursor.value;
        data modify storage bsc:probe copy.nested.b append value 40;
        execute store result score #append_read bsc.probe run data get storage bsc:probe copy.nested.b[3];
        data remove storage bsc:probe copy.flag;
        execute unless data storage bsc:probe copy.flag run scoreboard players set #remove_ok bsc.probe 1;
        execute store result storage bsc:probe stored int 1 run scoreboard players get #copy_read bsc.probe;
        execute store result score #roundtrip bsc.probe run data get storage bsc:probe stored;
        data modify storage bsc:probe text_copy set from storage bsc:probe value.text;
        summon minecraft:marker 0 100 0 {Tags:["bsc-probe-marker"]};
        execute if entity @e[type=minecraft:marker,tag=bsc-probe-marker,limit=1] run scoreboard players set #marker_found bsc.probe 1;
        execute store result score #marker_y bsc.probe run data get entity @e[type=minecraft:marker,tag=bsc-probe-marker,limit=1] Pos[1];
        kill @e[type=minecraft:marker,tag=bsc-probe-marker];
        execute unless entity @e[type=minecraft:marker,tag=bsc-probe-marker,limit=1] run scoreboard players set #marker_removed bsc.probe 1;
        scoreboard players set #done bsc.probe 1;
    };
    let computed = bool_probe_value();
    set_global_score("bool_probe_result", computed);
    raw {
        execute store result score #bool_result bsc.probe run scoreboard players get #__bs_global bs.probe.g.bool_probe_result;
    };
    let enum_computed = enum_probe_value();
    set_global_score("enum_probe_result", enum_computed);
    raw {
        execute store result score #enum_result bsc.probe run scoreboard players get #__bs_global bs.probe.g.enum_probe_result;
    };
    let struct_computed = struct_probe_value();
    set_global_score("struct_probe_result", struct_computed);
    raw {
        execute store result score #struct_result bsc.probe run scoreboard players get #__bs_global bs.probe.g.struct_probe_result;
    };
    let array_computed = array_probe_value();
    set_global_score("array_probe_result", array_computed);
    raw {
        execute store result score #array_result bsc.probe run scoreboard players get #__bs_global bs.probe.g.array_probe_result;
    };
    let tree_computed = tree_probe_value();
    set_global_score("tree_probe_result", tree_computed);
    raw {
        execute store result score #tree_result bsc.probe run scoreboard players get #__bs_global bs.probe.g.tree_probe_result;
    };
    let compile_computed = COMPILE_TOTAL;
    if COMPILE_SAME {
        set_global_score("compile_probe_result", compile_computed);
    };
    raw {
        execute store result score #compile_result bsc.probe run scoreboard players get #__bs_global bs.probe.g.compile_probe_result;
    };
    let unified_computed = unified_probe_value();
    set_global_score("unified_probe_result", unified_computed);
    raw {
        execute store result score #unified_result bsc.probe run scoreboard players get #__bs_global bs.probe.g.unified_probe_result;
        execute store result score #side_marker bsc.probe run scoreboard players get #__bs_global bs.probe.g.side_effect_marker;
        execute store result score #void_marker bsc.probe run scoreboard players get #__bs_global bs.probe.g.void_branch_marker;
    };
    let method_computed = method_probe_value();
    set_global_score("method_probe_result", method_computed);
    raw {
        execute store result score #method_result bsc.probe run scoreboard players get #__bs_global bs.probe.g.method_probe_result;
        execute store result score #touch_marker bsc.probe run scoreboard players get #__bs_global bs.probe.g.method_touch_marker;
    };
    let position_computed = position_probe_value();
    set_global_score("position_probe_result", position_computed);
    raw {
        execute store result score #position_result bsc.probe run scoreboard players get #__bs_global bs.probe.g.position_probe_result;
    };
    let generic_computed = generic_probe_value();
    set_global_score("generic_probe_result", generic_computed);
    raw {
        execute store result score #generic_result bsc.probe run scoreboard players get #__bs_global bs.probe.g.generic_probe_result;
    };
    let trait_computed = trait_probe_value();
    set_global_score("trait_probe_result", trait_computed);
    raw {
        execute store result score #trait_result bsc.probe run scoreboard players get #__bs_global bs.probe.g.trait_probe_result;
    };
    let stdlib_computed = stdlib_probe_value();
    set_global_score("stdlib_probe_result", stdlib_computed);
    raw {
        execute store result score #stdlib_result bsc.probe run scoreboard players get #__bs_global bs.probe.g.stdlib_probe_result;
    };
    let phase2_computed = phase2_probe_value();
    set_global_score("phase2_probe_result", phase2_computed);
    raw {
        execute store result score #phase2_result bsc.probe run scoreboard players get #__bs_global bs.probe.g.phase2_probe_result;
    };
}
