# Architecture

Module map and data flow for packrat. Unbuilt pieces are marked **planned**.

## Module map

| Module | Role | Status |
| --- | --- | --- |
| `index::hilbert` | 16-bit-per-axis Hilbert order key for a point in an extent | built |
| `index::packed` | Hilbert-packed R-tree builder, flat tree, `query` / `query_with` | built |
| ingest (FlatGeobuf / GeoJSON → EPSG:3857) | Load features used by PostGIS baselines | planned |
| `tile` | Tile bounds, buffer, clip, quantize | built |
| `mvt` | Hand-rolled protobuf wire format, commands, attributes | built |
| HTTP (`axum`) | `/tiles/{layer}/{z}/{x}/{y}.mvt`, TileJSON, `/health` | planned |
| bench harness | Tile list vs packrat, Martin, `ST_AsMVT` | planned |

## Data flow

```
[source data]
     |
     v
 ingest (planned): project to EPSG:3857, build item bboxes
     |
     v
 PackedRTreeBuilder::add / finish
     |
     v
 PackedRTree in memory
     |
     +-- tile request z/x/y
     |        |
     |        v
     |   tile bbox + buffer → query_with (query still planned)
     |        |
     |        v
     |   clip → quantize → MVT encode (built)
     |        |
     |        v
     |   HTTP response (planned)
     |
     +-- micro benches (built): build + query vs rstar
```

`encode_tile` takes features already in EPSG:3857. It does not query the index yet. The later HTTP path will call `query_with` with a reused `QueryScratch`, not the allocating `query()` iterator.

## Clip, quantize, encode

Points stay when they lie inside or on the buffered rectangle. Lines use Liang-Barsky. A line that leaves and re-enters becomes several parts. Polygons use Sutherland-Hodgman.

Sutherland-Hodgman returns one ring. When a concave polygon is cut into several pieces, the encoder joins those pieces with edges that lie on the clip boundary. That is the algorithm, not a second polygon.

Quantization uses `f64::round` on `(x - min_x) / width * extent` and `(max_y - y) / height * extent`, measured from the unbuffered tile origin. Consecutive duplicate points are dropped. A ring with fewer than 3 distinct points, or with zero shoelace area in `i64` tile coordinates, is dropped. Exterior rings have positive signed area with y down. Interior rings have negative area.

The encoder writes MVT v2.1 by hand. Rings omit the closing vertex because `ClosePath` implies it. A layer whose features all clip away is omitted. If no layer remains, `encode_tile` returns an empty `Vec`.

See also [index.md](index.md), [benchmarks.md](benchmarks.md), and [decisions.md](decisions.md).
