namespace std;

export INFINITE;
export give;
export give_hidden;
export clear;
export clear_all;

// Largest finite duration accepted by the `effect` command.
const INFINITE = 1000000;

fn give(target: Selector, effect: Text, seconds: const Int, amplifier: const Int) {
    mc_effect("give", target, effect, seconds, amplifier);
}

// Same as `give` with the hide-particles flag enabled.
fn give_hidden(target: Selector, effect: Text, seconds: const Int, amplifier: const Int) {
    mc_effect("give", target, effect, seconds, amplifier, "true");
}

fn clear(target: Selector, effect: Text) {
    mc_effect("clear", target, effect);
}

fn clear_all(target: Selector) {
    mc_effect("clear", target);
}
