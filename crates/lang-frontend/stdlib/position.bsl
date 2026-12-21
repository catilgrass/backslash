namespace std;

export Vector3;
export position;

struct Vector3 {
    x: Int,
    y: Int,
    z: Int,
}

fn position() -> Vector3 {
    return Vector3 {
        x: position_int("x"),
        y: position_int("y"),
        z: position_int("z"),
    };
}
