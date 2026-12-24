namespace std;

export exists;

// Template over `entity_count`: returns true when the selector matches at
// least one entity.
fn exists(target: Selector) -> Bool {
    return entity_count(target) > 0;
}
