# Architecture

Module map and data flow for packrat. Unbuilt pieces are marked **planned**.

## Module map

| Module | Role | Status |
| --- | --- | --- |
| `index::hilbert` | 16-bit-per-axis Hilbert order key for a point in an extent | built |
| `index::packed` | Hilbert-packed R-tree builder, flat tree, `query` / `query_with` | built |
| ingest (FlatGeobuf / GeoJSON → EPSG:3857) | Load features used by PostGIS baselines | planned |
| MVT encoder | Hand-rolled protobuf wire format, commands, attributes | planned |
| clip / quantize | Sutherland-Hodgman, Liang-Barsky, extent quantize | planned |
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
     +-- tile request z/x/y (planned)
     |        |
     |        v
     |   tile bbox + buffer → query_with
     |        |
     |        v
     |   clip → quantize → MVT encode (planned)
     |        |
     |        v
     |   HTTP response (planned)
     |
     +-- micro benches (built): build + query vs rstar
```

Today only the index path is real. The tile pipeline will call `query_with` with a reused `QueryScratch`, not the allocating `query()` iterator.

See also [index.md](index.md), [benchmarks.md](benchmarks.md), and [decisions.md](decisions.md).
