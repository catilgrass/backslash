//! Resolved compile-time NBT values and their SNBT rendering.

/// The resolved tag kind of an NBT value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NbtKind {
    /// A byte tag.
    Byte,
    /// A short tag.
    Short,
    /// An int tag.
    Int,
    /// A long tag.
    Long,
    /// A float tag.
    Float,
    /// A double tag.
    Double,
    /// A string tag.
    String,
    /// A byte array tag.
    ByteArray,
    /// An int array tag.
    IntArray,
    /// A long array tag.
    LongArray,
    /// A list tag.
    List,
    /// A compound tag.
    Compound,
}

impl NbtKind {
    /// Returns the lower-case NBT type name used in diagnostics.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Byte => "byte",
            Self::Short => "short",
            Self::Int => "int",
            Self::Long => "long",
            Self::Float => "float",
            Self::Double => "double",
            Self::String => "string",
            Self::ByteArray => "byte array",
            Self::IntArray => "int array",
            Self::LongArray => "long array",
            Self::List => "list",
            Self::Compound => "compound",
        }
    }
}

/// A fully resolved compile-time NBT value.
#[derive(Clone, Debug, PartialEq)]
pub enum NbtValue {
    /// A byte tag.
    Byte(i8),
    /// A short tag.
    Short(i16),
    /// An int tag.
    Int(i32),
    /// A long tag.
    Long(i64),
    /// A float tag.
    Float(f32),
    /// A double tag.
    Double(f64),
    /// A string tag.
    String(String),
    /// A byte array tag.
    ByteArray(Vec<i8>),
    /// An int array tag.
    IntArray(Vec<i32>),
    /// A long array tag.
    LongArray(Vec<i64>),
    /// A list tag.
    List(Vec<Self>),
    /// A compound tag in source order.
    Compound(Vec<(String, Self)>),
}

impl NbtValue {
    /// Returns the NBT tag kind of this value.
    pub const fn kind(&self) -> NbtKind {
        match self {
            Self::Byte(_) => NbtKind::Byte,
            Self::Short(_) => NbtKind::Short,
            Self::Int(_) => NbtKind::Int,
            Self::Long(_) => NbtKind::Long,
            Self::Float(_) => NbtKind::Float,
            Self::Double(_) => NbtKind::Double,
            Self::String(_) => NbtKind::String,
            Self::ByteArray(_) => NbtKind::ByteArray,
            Self::IntArray(_) => NbtKind::IntArray,
            Self::LongArray(_) => NbtKind::LongArray,
            Self::List(_) => NbtKind::List,
            Self::Compound(_) => NbtKind::Compound,
        }
    }

    /// Renders this value as compact SNBT.
    pub fn to_snbt(&self) -> String {
        let mut output = String::new();
        self.write_snbt(&mut output);
        output
    }

    fn write_snbt(&self, output: &mut String) {
        match self {
            Self::Byte(value) => {
                output.push_str(&value.to_string());
                output.push('b');
            }
            Self::Short(value) => {
                output.push_str(&value.to_string());
                output.push('s');
            }
            Self::Int(value) => output.push_str(&value.to_string()),
            Self::Long(value) => {
                output.push_str(&value.to_string());
                output.push('L');
            }
            Self::Float(value) => {
                output.push_str(&format_f32(*value));
                output.push('f');
            }
            Self::Double(value) => {
                output.push_str(&format_f64(*value));
                output.push('d');
            }
            Self::String(value) => output.push_str(&quoted_snbt_string(value)),
            Self::ByteArray(values) => {
                output.push_str("[B;");
                write_array(output, values, |output, value| {
                    output.push_str(&value.to_string());
                    output.push('b');
                });
                output.push(']');
            }
            Self::IntArray(values) => {
                output.push_str("[I;");
                write_array(output, values, |output, value| {
                    output.push_str(&value.to_string());
                });
                output.push(']');
            }
            Self::LongArray(values) => {
                output.push_str("[L;");
                write_array(output, values, |output, value| {
                    output.push_str(&value.to_string());
                    output.push('L');
                });
                output.push(']');
            }
            Self::List(values) => {
                output.push('[');
                write_values(output, values);
                output.push(']');
            }
            Self::Compound(entries) => {
                output.push('{');
                for (index, (key, value)) in entries.iter().enumerate() {
                    if index > 0 {
                        output.push(',');
                    }
                    output.push_str(&snbt_key(key));
                    output.push(':');
                    value.write_snbt(output);
                }
                output.push('}');
            }
        }
    }
}

fn write_array<T>(output: &mut String, values: &[T], mut write: impl FnMut(&mut String, &T)) {
    for (index, value) in values.iter().enumerate() {
        if index > 0 {
            output.push(',');
        }
        write(output, value);
    }
}

fn write_values(output: &mut String, values: &[NbtValue]) {
    for (index, value) in values.iter().enumerate() {
        if index > 0 {
            output.push(',');
        }
        value.write_snbt(output);
    }
}

fn format_f32(value: f32) -> String {
    let mut text = value.to_string();
    if !text.contains('.') && !text.contains('e') && !text.contains('E') {
        text.push_str(".0");
    }
    text
}

fn format_f64(value: f64) -> String {
    let mut text = value.to_string();
    if !text.contains('.') && !text.contains('e') && !text.contains('E') {
        text.push_str(".0");
    }
    text
}

fn snbt_key(key: &str) -> String {
    let mut characters = key.chars();
    let can_be_bare = characters
        .next()
        .is_some_and(|character| character.is_ascii_alphabetic() || character == '_')
        && characters.all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '_' | '-' | '.')
        });
    if can_be_bare {
        key.to_owned()
    } else {
        quoted_snbt_string(key)
    }
}

fn quoted_snbt_string(value: &str) -> String {
    let delimiter = if value.contains('"') && !value.contains('\'') {
        '\''
    } else {
        '"'
    };
    let mut output = String::new();
    output.push(delimiter);
    for character in value.chars() {
        if character == '\\' || character == delimiter {
            output.push('\\');
        }
        output.push(character);
    }
    output.push(delimiter);
    output
}
