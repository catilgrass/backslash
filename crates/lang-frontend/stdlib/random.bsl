namespace std;

export chance;

// Returns true with the given probability. `probability` is compile-time text
// holding a JSON number from 0 through 1, for example `"0.25"`. The predicate
// is evaluated by Minecraft for each call.
fn chance(probability: Text) -> Bool {
    let predicate = "{\"condition\":\"minecraft:random_chance\",\"chance\":" + probability + "}";
    return predicate_matches(predicate) > 0;
}
