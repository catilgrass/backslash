namespace std;

export holding_item;
export holding_custom;

// Builds an entity_properties predicate for the current entity's main hand.
// `item` is an item resource location.
fn holding_item(item: Text) -> Bool {
    let predicate = "{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"equipment\":{\"mainhand\":{\"items\":[\"" + item + "\"]}}}}";
    return predicate_matches(predicate) > 0;
}

#if BACKEND_1_20_1 || BACKEND_1_20_2 || BACKEND_1_20_3 || BACKEND_1_20_4
// Matches when the main hand holds `item` with the NBT compound `data`.
fn holding_custom(item: Text, data: Text) -> Bool {
    let predicate = "{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"equipment\":{\"mainhand\":{\"items\":[\"" + item + "\"],\"nbt\":\"" + data + "\"}}}}";
    return predicate_matches(predicate) > 0;
}
#else
// Matches when the main hand holds `item` with the custom data compound `data`.
fn holding_custom(item: Text, data: Text) -> Bool {
    let predicate = "{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"equipment\":{\"mainhand\":{\"items\":[\"" + item + "\"],\"predicates\":{\"minecraft:custom_data\":\"" + data + "\"}}}}}";
    return predicate_matches(predicate) > 0;
}
#endif
