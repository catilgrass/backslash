namespace probe;

use std.exe;
use std.time;

struct NestedValue {
    value: Int,
    items: Array<Int>,
}

struct TaskHolder {
    task: Task<Int>,
    label: Int,
}

struct Counter {
    value: Int,
}

impl Counter {
    async fn add(self, amount: Int) -> Counter {
        await wait(1);
        return Counter { value: self.value + amount };
    }
    async fn read(self) -> Int {
        return self.value;
    }
}

trait AsyncProduce {
    async fn produce(self) -> Int;
}

impl AsyncProduce for Int {
    async fn produce(self) -> Int {
        await wait(1);
        return self * 2;
    }
}

async fn prompt_value(n: Int) -> Int {
    set_global_score("prompt_immediate", 1);
    return n + 2;
}

async fn slow_value(n: Int) -> Int {
    await wait(1);
    return n * 10;
}

async fn make_nested(n: Int) -> NestedValue {
    await wait(1);
    return NestedValue { value: n, items: [n, n + 1, n + 2] };
}

async fn overloaded(x: Int) -> Int {
    return x + 1;
}

async fn overloaded(x: Bool) -> Int {
    if x {
        return 10;
    };
    return 20;
}

async fn identity<T>(value: T) -> T {
    await wait(1);
    return value;
}

async fn order_task_a() -> Int {
    await wait(5);
    let seq = global_score("order_seq") + 1;
    set_global_score("order_seq", seq);
    set_global_score("order_a_order", seq);
    return 11;
}

async fn order_task_b() -> Int {
    await wait(5);
    let seq = global_score("order_seq") + 1;
    set_global_score("order_seq", seq);
    set_global_score("order_b_order", seq);
    return 22;
}

async fn delayed_child() -> Int {
    await wait_until(true);
    return game_time();
}

async fn delayed_parent() -> Int {
    await wait(2);
    let spawned_at = game_time();
    let child = spawn delayed_child();
    let child_tick = await child;
    set_global_score("delayed_spawn_at", spawned_at);
    set_global_score("delayed_child_at", child_tick);
    return child_tick - spawned_at;
}

async fn hook_task() -> Int {
    await wait(1);
    set_global_score("hook_spawn_ok", 1);
    return 5;
}

async fn ctx_worker() {
    await wait(3);
    let x = position_int("x");
    let y = position_int("y");
    let z = position_int("z");
    set_global_score("context_x", x);
    set_global_score("context_y", y);
    set_global_score("context_z", z);
    if x == 12 && y == 34 && z == 56 {
        set_global_score("context_ok", 1);
    };
    publish();
}

async fn long_sleeper() {
    await wait(1000);
}

async fn cancel_waiter(target: Task<Void>) {
    await target;
    set_global_score("waiter_ran", 1);
}

pub fn publish() {
    raw {
        scoreboard players set #prompt_immediate bsc.probe 0;
        execute store result score #prompt_immediate bsc.probe run scoreboard players get #__bs_global bs.probe.g.prompt_immediate;
        scoreboard players set #immediate_ok bsc.probe 0;
        execute store result score #immediate_ok bsc.probe run scoreboard players get #__bs_global bs.probe.g.immediate_ok;
        scoreboard players set #repeat_await_ok bsc.probe 0;
        execute store result score #repeat_await_ok bsc.probe run scoreboard players get #__bs_global bs.probe.g.repeat_await_ok;
        scoreboard players set #main_wait_ok bsc.probe 0;
        execute store result score #main_wait_ok bsc.probe run scoreboard players get #__bs_global bs.probe.g.main_wait_ok;
        scoreboard players set #scheduler_before_hook_ok bsc.probe 0;
        execute store result score #scheduler_before_hook_ok bsc.probe run scoreboard players get #__bs_global bs.probe.g.scheduler_before_hook_ok;
        scoreboard players set #order_main_order bsc.probe 0;
        execute store result score #order_main_order bsc.probe run scoreboard players get #__bs_global bs.probe.g.order_main_order;
        scoreboard players set #order_a_order bsc.probe 0;
        execute store result score #order_a_order bsc.probe run scoreboard players get #__bs_global bs.probe.g.order_a_order;
        scoreboard players set #order_b_order bsc.probe 0;
        execute store result score #order_b_order bsc.probe run scoreboard players get #__bs_global bs.probe.g.order_b_order;
        scoreboard players set #task_results_ok bsc.probe 0;
        execute store result score #task_results_ok bsc.probe run scoreboard players get #__bs_global bs.probe.g.task_results_ok;
        scoreboard players set #wait_until_ok bsc.probe 0;
        execute store result score #wait_until_ok bsc.probe run scoreboard players get #__bs_global bs.probe.g.wait_until_ok;
        scoreboard players set #nested_async_result_ok bsc.probe 0;
        execute store result score #nested_async_result_ok bsc.probe run scoreboard players get #__bs_global bs.probe.g.nested_async_result_ok;
        scoreboard players set #task_holder_ok bsc.probe 0;
        execute store result score #task_holder_ok bsc.probe run scoreboard players get #__bs_global bs.probe.g.task_holder_ok;
        scoreboard players set #task_array_ok bsc.probe 0;
        execute store result score #task_array_ok bsc.probe run scoreboard players get #__bs_global bs.probe.g.task_array_ok;
        scoreboard players set #members_ok bsc.probe 0;
        execute store result score #members_ok bsc.probe run scoreboard players get #__bs_global bs.probe.g.members_ok;
        scoreboard players set #delayed_child_next_tick bsc.probe 0;
        execute store result score #delayed_child_next_tick bsc.probe run scoreboard players get #__bs_global bs.probe.g.delayed_child_next_tick;
        scoreboard players set #hook_spawn_ok bsc.probe 0;
        execute store result score #hook_spawn_ok bsc.probe run scoreboard players get #__bs_global bs.probe.g.hook_spawn_ok;
        scoreboard players set #context_x bsc.probe 0;
        execute store result score #context_x bsc.probe run scoreboard players get #__bs_global bs.probe.g.context_x;
        scoreboard players set #context_y bsc.probe 0;
        execute store result score #context_y bsc.probe run scoreboard players get #__bs_global bs.probe.g.context_y;
        scoreboard players set #context_z bsc.probe 0;
        execute store result score #context_z bsc.probe run scoreboard players get #__bs_global bs.probe.g.context_z;
        scoreboard players set #context_ok bsc.probe 0;
        execute store result score #context_ok bsc.probe run scoreboard players get #__bs_global bs.probe.g.context_ok;
        scoreboard players set #waiter_ran bsc.probe 0;
        execute store result score #waiter_ran bsc.probe run scoreboard players get #__bs_global bs.probe.g.waiter_ran;
        scoreboard players set #limit_before bsc.probe 0;
        execute store result score #limit_before bsc.probe run scoreboard players get #__bs_global bs.probe.g.limit_before;
        scoreboard players set #limit_after bsc.probe 0;
        execute store result score #limit_after bsc.probe run scoreboard players get #__bs_global bs.probe.g.limit_after;
        scoreboard players set #cancel_repeated_done bsc.probe 0;
        execute store result score #cancel_repeated_done bsc.probe run scoreboard players get #__bs_global bs.probe.g.cancel_repeated_done;
    };
}

pub fn setup() {
    raw {
        scoreboard objectives add bsc.probe dummy;
    };
}

pub fn ctx_entry() {
    let t = spawn ctx_worker();
}

pub fn cancel_propagate() {
    let target = spawn long_sleeper();
    let waiter = spawn cancel_waiter(target);
    target.cancel();
    publish();
}

pub fn cancel_repeated() {
    let t = spawn long_sleeper();
    t.cancel();
    t.cancel();
    set_global_score("cancel_repeated_done", 1);
    publish();
}

async fn limit_holder() {
    await wait(1000);
}

pub fn task_limit_hit() {
    set_global_score("limit_before", 1);
    set_global_score("limit_after", 0);
    publish();
    let first = spawn limit_holder();
    let second = spawn limit_holder();
    spawn limit_holder();
    set_global_score("limit_after", 1);
    publish();
}

hook tick {
    state initialized = 0;
    state observed = 0;
    if initialized == 0 {
        set_global_score("prompt_immediate", 0);
        set_global_score("immediate_ok", 0);
        set_global_score("repeat_await_ok", 0);
        set_global_score("main_wait_ok", 0);
        set_global_score("scheduler_before_hook_ok", 0);
        set_global_score("order_seq", 0);
        set_global_score("order_main_order", 0);
        set_global_score("order_a_order", 0);
        set_global_score("order_b_order", 0);
        set_global_score("task_results_ok", 0);
        set_global_score("wait_until_ok", 0);
        set_global_score("nested_async_result_ok", 0);
        set_global_score("task_holder_ok", 0);
        set_global_score("task_array_ok", 0);
        set_global_score("members_ok", 0);
        set_global_score("delayed_child_next_tick", 0);
        set_global_score("hook_spawn_ok", 0);
        set_global_score("hook_observed_tick", 0);
        set_global_score("main_resumed_flag", 0);
        set_global_score("main_resumed_tick", 0);
        set_global_score("context_x", 0);
        set_global_score("context_y", 0);
        set_global_score("context_z", 0);
        set_global_score("context_ok", 0);
        set_global_score("waiter_ran", 0);
        set_global_score("limit_before", 0);
        set_global_score("limit_after", 0);
        set_global_score("cancel_repeated_done", 0);
        spawn hook_task();
        initialized = 1;
    };
    if observed == 0 {
        if global_score("main_resumed_flag") == 1 {
            set_global_score("hook_observed_tick", game_time());
            observed = 1;
        };
    };
}

async fn main() {
    let q = spawn prompt_value(5);
    if global_score("prompt_immediate") == 1 {
        set_global_score("immediate_ok", 1);
    };
    let q_first = await q;
    let q_again = await q;
    if q_first == 7 && q_again == 7 {
        set_global_score("repeat_await_ok", 1);
    };
    q.cancel();
    q.cancel();

    let start = game_time();
    await wait(5);
    let elapsed = game_time() - start;
    if elapsed == 5 {
        set_global_score("main_wait_ok", 1);
    };
    let resumed = game_time();
    set_global_score("main_resumed_tick", resumed);
    set_global_score("main_resumed_flag", 1);
    await wait(1);
    if global_score("hook_observed_tick") == resumed {
        set_global_score("scheduler_before_hook_ok", 1);
    };

    let task_a = spawn order_task_a();
    let task_b = spawn order_task_b();
    await wait(5);
    let seq = global_score("order_seq") + 1;
    set_global_score("order_seq", seq);
    set_global_score("order_main_order", seq);
    let a_result = await task_a;
    let b_result = await task_b;
    if a_result == 11 && b_result == 22 {
        set_global_score("task_results_ok", 1);
    };

    let target = game_time() + 4;
    await wait_until(game_time() >= target);
    if game_time() == target {
        set_global_score("wait_until_ok", 1);
    };

    let nested_task = spawn make_nested(4);
    let nested = await nested_task;
    if nested.value == 4 && nested.items.len() == 3 && nested.items[2] == 6 {
        set_global_score("nested_async_result_ok", 1);
    };
    let holder = TaskHolder { task: spawn slow_value(3), label: 9 };
    let holder_copy = holder;
    let held_one = await holder.task;
    let held_two = await holder_copy.task;
    if held_one == 30 && held_two == 30 && holder_copy.label == 9 {
        set_global_score("task_holder_ok", 1);
    };
    let tasks: Array<Task<Int>> = [spawn slow_value(1), spawn slow_value(2)];
    let array_one = await tasks[0];
    let array_two = await tasks[1];
    if array_one == 10 && array_two == 20 {
        set_global_score("task_array_ok", 1);
    };

    let counter = Counter { value: 1 };
    let counter_two = await counter.add(4);
    let counter_value = await counter_two.read();
    let produced = await 5.produce();
    let ov_int = await overloaded(6);
    let ov_bool = await overloaded(false);
    let generic_value = await identity::<Int>(7);
    if counter_value == 5 && produced == 10 && ov_int == 7 && ov_bool == 20 && generic_value == 7 {
        set_global_score("members_ok", 1);
    };

    let parent_task = spawn delayed_parent();
    let delay = await parent_task;
    if delay == 1 {
        set_global_score("delayed_child_next_tick", 1);
    };

    publish();
}
