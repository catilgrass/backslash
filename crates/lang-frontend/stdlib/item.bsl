namespace std;

export give_stack;
export give_custom;

// Gives a complete target-valid item argument. Use this for components or
// item syntax that the helpers below do not cover.
fn give_stack(target: Selector, stack: Text) {
    mc_give(target, stack, 1);
}

fn give_stack(target: Selector, stack: Text, count: const Int) {
    mc_give(target, stack, count);
}

#if BACKEND_1_20_1 || BACKEND_1_20_2 || BACKEND_1_20_3 || BACKEND_1_20_4
// Adds an NBT compound to an item stack with the pre-1.20.5 suffix form.
fn give_custom(target: Selector, item: Text, data: Text) {
    let stack = "" + item + data;
    mc_give(target, stack, 1);
}

fn give_custom(target: Selector, item: Text, count: const Int, data: Text) {
    let stack = "" + item + data;
    mc_give(target, stack, count);
}
#else
// Adds custom data through the 1.20.5+ data component syntax.
fn give_custom(target: Selector, item: Text, data: Text) {
    let stack = "" + item + "[minecraft:custom_data=" + data + "]";
    mc_give(target, stack, 1);
}

fn give_custom(target: Selector, item: Text, count: const Int, data: Text) {
    let stack = "" + item + "[minecraft:custom_data=" + data + "]";
    mc_give(target, stack, count);
}
#endif
