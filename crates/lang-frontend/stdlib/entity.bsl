namespace std;

export tag_add;
export tag_remove;
export teleport_to;
export teleport_to_position;
export kill_entity;

fn tag_add(target: Selector, tag: Text) {
    mc_tag(target, "add", tag);
}

fn tag_remove(target: Selector, tag: Text) {
    mc_tag(target, "remove", tag);
}

fn teleport_to(target: Selector, destination: Selector) {
    mc_tp(target, destination);
}

fn teleport_to_position(target: Selector, x: const Int, y: const Int, z: const Int) {
    mc_tp(target, x, y, z);
}

fn kill_entity(target: Selector) {
    mc_kill(target);
}
