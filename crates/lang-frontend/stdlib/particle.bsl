namespace std;

export spawn_here;
export spawn_at;
export spawn_area;

// Particle commands take decimal values and multi-token coordinates as
// compile-time `Text` arguments.

// Spawns `count` particles of `name` at the current position with no spread.
fn spawn_here(name: Text, count: const Int) {
    mc_particle(name, "~ ~ ~", "0 0 0", "0", count);
}

// Spawns `count` particles of `name` at the compile-time position `pos`
// written as `"x y z"`, for example `"~ ~1 ~"`.
fn spawn_at(name: Text, pos: Text, count: const Int) {
    mc_particle(name, pos, "0 0 0", "0", count);
}

// Full particle form: `pos`, `delta`, and `speed` are compile-time text such
// as `"~ ~1 ~"`, `"0.5 1 0.5"`, and `"0.2"`.
fn spawn_area(name: Text, pos: Text, delta: Text, speed: Text, count: const Int) {
    mc_particle(name, pos, delta, speed, count);
}
