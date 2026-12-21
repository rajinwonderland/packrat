//! Feature geometry and attributes in EPSG:3857.

/// A point in EPSG:3857 meters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coord {
    /// Easting.
    pub x: f64,
    /// Northing.
    pub y: f64,
}

impl Coord {
    /// Create a coordinate. Finiteness is checked at encode time.
    pub fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    /// True when both ordinates are finite.
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}

/// Geometry already projected to EPSG:3857.
#[derive(Clone, Debug, PartialEq)]
pub enum Geometry {
    /// One point.
    Point(Coord),
    /// Zero or more points.
    MultiPoint(Vec<Coord>),
    /// One line, at least two points before clipping.
    LineString(Vec<Coord>),
    /// Several lines.
    MultiLineString(Vec<Vec<Coord>>),
    /// Rings. The first ring is the exterior. Later rings are holes.
    Polygon(Vec<Vec<Coord>>),
    /// Several polygons, each with its own rings.
    MultiPolygon(Vec<Vec<Vec<Coord>>>),
}

/// A feature attribute.
///
/// Dedup treats each variant as a distinct type. `Int(1)`, `Uint(1)`, and
/// `Double(1.0)` are different values. Floats compare by bit pattern.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// UTF-8 string.
    String(String),
    /// 32-bit float.
    Float(f32),
    /// 64-bit float.
    Double(f64),
    /// Signed integer stored as `int_value`.
    Int(i64),
    /// Unsigned integer stored as `uint_value`.
    Uint(u64),
    /// Signed integer stored with zigzag as `sint_value`.
    Sint(i64),
    /// Boolean.
    Bool(bool),
}

impl Value {
    /// True when a float or double is finite. Other variants are always finite.
    pub fn is_finite(&self) -> bool {
        match self {
            Value::Float(v) => v.is_finite(),
            Value::Double(v) => v.is_finite(),
            _ => true,
        }
    }
}

/// One feature to clip and encode.
///
/// `encode_tile` borrows features. The caller does not clone them per tile.
#[derive(Clone, Debug, PartialEq)]
pub struct Feature {
    /// Optional feature id written to the tile.
    pub id: Option<u64>,
    /// Geometry in EPSG:3857.
    pub geometry: Geometry,
    /// Attributes. Keys must be unique within the feature.
    pub properties: Vec<(String, Value)>,
}

/// A named layer whose features are borrowed.
///
/// `features` is a slice of references so a request can point at a subset of
/// stored features without cloning them.
#[derive(Clone, Copy, Debug)]
pub struct Layer<'a> {
    /// Layer name written to the tile.
    pub name: &'a str,
    /// Features to clip and encode, in order.
    pub features: &'a [&'a Feature],
}

impl<'a> Layer<'a> {
    /// Borrow a layer name and a slice of feature references.
    pub fn new(name: &'a str, features: &'a [&'a Feature]) -> Self {
        Self { name, features }
    }
}
