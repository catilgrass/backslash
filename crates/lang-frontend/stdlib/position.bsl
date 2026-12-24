namespace std;

export Vector3;
export position;

struct Vector3 {
    x: Int,
    y: Int,
    z: Int,
}

// Arithmetic follows 32-bit score semantics, including wrapping overflow.
// `distance_squared` also wraps when a coordinate difference exceeds 46340
// in absolute value, because the squared term no longer fits in 32 bits.
impl Vector3 {
    fn add(self, other: Vector3) -> Vector3 {
        return Vector3 {
            x: self.x + other.x,
            y: self.y + other.y,
            z: self.z + other.z,
        };
    }

    fn sub(self, other: Vector3) -> Vector3 {
        return Vector3 {
            x: self.x - other.x,
            y: self.y - other.y,
            z: self.z - other.z,
        };
    }

    fn scale(self, factor: Int) -> Vector3 {
        return Vector3 {
            x: self.x * factor,
            y: self.y * factor,
            z: self.z * factor,
        };
    }

    fn distance_squared(self, other: Vector3) -> Int {
        let dx = self.x - other.x;
        let dy = self.y - other.y;
        let dz = self.z - other.z;
        return dx * dx + dy * dy + dz * dz;
    }

    fn manhattan_distance(self, other: Vector3) -> Int {
        let dx = self.x - other.x;
        let dy = self.y - other.y;
        let dz = self.z - other.z;
        if dx < 0 {
            dx = 0 - dx;
        };
        if dy < 0 {
            dy = 0 - dy;
        };
        if dz < 0 {
            dz = 0 - dz;
        };
        return dx + dy + dz;
    }
}

fn position() -> Vector3 {
    return Vector3 {
        x: position_int("x"),
        y: position_int("y"),
        z: position_int("z"),
    };
}
