//! Hand-written Mapbox Vector Tile encoder.
//!
//! The encoder writes protobuf bytes directly. Decoding in tests uses prost.

mod encode;
mod wire;

use std::collections::HashSet;

use crate::tile::{
    buffered_bounds, clip_geometry, quantize_geometry, tile_bounds, BufferedRect, Feature, Layer,
    TileError, TileId, TileOptions,
};

/// Encode borrowed layers into MVT bytes.
///
/// Each feature is clipped to the buffered tile, quantized, and written with
/// the hand-rolled encoder. A layer whose features all clip away is omitted.
/// If no layer remains, the result is an empty `Vec`, not an empty tile message.
///
/// Quantization uses `f64::round` on `(x - min_x) / width * extent` and
/// `(max_y - y) / height * extent`, measured from the unbuffered tile origin.
/// Buffer coordinates may land outside `0 .. extent`.
///
/// Rings omit the closing vertex. `ClosePath` implies that close. Every written
/// layer has `version = 2`.
///
/// The caller keeps ownership of features. This function does not clone them.
///
/// # Errors
///
/// - [`EncodeError::Tile`] for a bad tile id or zero extent
/// - [`EncodeError::EmptyLayerName`] when a layer name is empty
/// - [`EncodeError::DuplicateLayerName`] when two layers share a byte-identical name
/// - [`EncodeError::NonFiniteCoordinate`] for NaN or infinite geometry
/// - [`EncodeError::NonFiniteProperty`] for a NaN or infinite float or double
/// - [`EncodeError::DuplicatePropertyKey`] when one feature repeats a key
///
/// A ring that collapses after quantization is dropped. That is not an error.
///
/// # Complexity
///
/// Linear in the number of vertices and attributes, plus the clip of each
/// geometry against four rectangle edges.
///
/// # Examples
///
/// ```
/// use packrat::{encode_tile, Coord, Feature, Geometry, Layer, TileId, TileOptions};
///
/// let feature = Feature {
///     id: Some(1),
///     geometry: Geometry::Point(Coord::new(0.0, 0.0)),
///     properties: Vec::new(),
/// };
/// let features = [&feature];
/// let layer = Layer::new("points", &features);
/// let bytes = encode_tile(TileId::new(0, 0, 0), &[layer], TileOptions::default()).unwrap();
/// assert!(!bytes.is_empty());
/// ```
pub fn encode_tile(
    tile: TileId,
    layers: &[Layer<'_>],
    options: TileOptions,
) -> Result<Vec<u8>, EncodeError> {
    let options = options.validate().map_err(EncodeError::Tile)?;
    let bounds = tile_bounds(tile).map_err(EncodeError::Tile)?;
    let buffered = buffered_bounds(tile, options).map_err(EncodeError::Tile)?;
    let rect = BufferedRect {
        min_x: buffered.min_x,
        min_y: buffered.min_y,
        max_x: buffered.max_x,
        max_y: buffered.max_y,
    };

    let mut seen_names = HashSet::new();
    for layer in layers {
        if layer.name.is_empty() {
            return Err(EncodeError::EmptyLayerName);
        }
        if !seen_names.insert(layer.name) {
            return Err(EncodeError::DuplicateLayerName {
                name: layer.name.to_string(),
            });
        }
    }

    let mut encoded_layers = Vec::new();
    for (layer_index, layer) in layers.iter().enumerate() {
        let mut kept = Vec::new();
        for (feature_index, feature) in layer.features.iter().enumerate() {
            validate_feature(layer_index, feature_index, feature)?;
            let Some(clipped) = clip_geometry(&feature.geometry, rect) else {
                continue;
            };
            let Some(quantized) = quantize_geometry(&clipped, bounds, options) else {
                continue;
            };
            kept.push((feature, quantized));
        }
        if kept.is_empty() {
            continue;
        }
        let encoded_features: Vec<encode::EncodedFeature<'_>> = kept
            .iter()
            .map(|(feature, quantized)| encode::EncodedFeature {
                id: feature.id,
                geometry: quantized,
                properties: &feature.properties,
            })
            .collect();
        encoded_layers.push(encode::encode_layer(
            layer.name,
            options.extent,
            &encoded_features,
        ));
    }

    if encoded_layers.is_empty() {
        Ok(Vec::new())
    } else {
        Ok(encode::encode_layers(&encoded_layers))
    }
}

fn validate_feature(
    layer: usize,
    feature_index: usize,
    feature: &Feature,
) -> Result<(), EncodeError> {
    if !geometry_finite(&feature.geometry) {
        return Err(EncodeError::NonFiniteCoordinate {
            layer,
            feature: feature_index,
        });
    }
    let mut seen = HashSet::new();
    for (key, value) in &feature.properties {
        if !seen.insert(key.as_str()) {
            return Err(EncodeError::DuplicatePropertyKey {
                layer,
                feature: feature_index,
                key: key.clone(),
            });
        }
        if !value.is_finite() {
            return Err(EncodeError::NonFiniteProperty {
                layer,
                feature: feature_index,
                key: key.clone(),
            });
        }
    }
    Ok(())
}

fn geometry_finite(geometry: &crate::tile::Geometry) -> bool {
    match geometry {
        crate::tile::Geometry::Point(p) => p.is_finite(),
        crate::tile::Geometry::MultiPoint(points) => points.iter().all(|p| p.is_finite()),
        crate::tile::Geometry::LineString(line) => line.iter().all(|p| p.is_finite()),
        crate::tile::Geometry::MultiLineString(lines) => {
            lines.iter().all(|line| line.iter().all(|p| p.is_finite()))
        }
        crate::tile::Geometry::Polygon(rings) => {
            rings.iter().all(|ring| ring.iter().all(|p| p.is_finite()))
        }
        crate::tile::Geometry::MultiPolygon(polys) => polys
            .iter()
            .all(|rings| rings.iter().all(|ring| ring.iter().all(|p| p.is_finite()))),
    }
}

/// Errors from [`encode_tile`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EncodeError {
    /// Tile id or options failed validation.
    Tile(TileError),
    /// A layer name was empty.
    EmptyLayerName,
    /// Two layers used the same name.
    DuplicateLayerName {
        /// Repeated layer name.
        name: String,
    },
    /// A geometry coordinate was NaN or infinite.
    NonFiniteCoordinate {
        /// Layer index in the input slice.
        layer: usize,
        /// Feature index within that layer.
        feature: usize,
    },
    /// A float or double property was NaN or infinite.
    NonFiniteProperty {
        /// Layer index in the input slice.
        layer: usize,
        /// Feature index within that layer.
        feature: usize,
        /// Property key.
        key: String,
    },
    /// One feature used the same property key twice.
    DuplicatePropertyKey {
        /// Layer index in the input slice.
        layer: usize,
        /// Feature index within that layer.
        feature: usize,
        /// Repeated key.
        key: String,
    },
}

impl std::fmt::Display for EncodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EncodeError::Tile(err) => write!(f, "{err}"),
            EncodeError::EmptyLayerName => write!(f, "layer name must not be empty"),
            EncodeError::DuplicateLayerName { name } => {
                write!(f, "layer name {name} is repeated")
            }
            EncodeError::NonFiniteCoordinate { layer, feature } => {
                write!(
                    f,
                    "layer {layer} feature {feature} has a non-finite coordinate"
                )
            }
            EncodeError::NonFiniteProperty {
                layer,
                feature,
                key,
            } => write!(
                f,
                "layer {layer} feature {feature} property {key} is non-finite"
            ),
            EncodeError::DuplicatePropertyKey {
                layer,
                feature,
                key,
            } => write!(
                f,
                "layer {layer} feature {feature} repeats property key {key}"
            ),
        }
    }
}

impl std::error::Error for EncodeError {}
