# Facade measurements by operation

The original Arris 0.11.1 run recorded elapsed time around each operation for every completed panel. Dividing the accumulated milliseconds by the 10,000 completed panels gives the means below. On eight threads these intervals overlap. The last column gives the separately measured wall time of the whole build. The archived source uses the default allocator. The output does not identify the runtime heap. [Raw log](../perf-results.txt) · [timed operations](../arris-perf/src/main.rs) · [dependency pin](../arris-perf/Cargo.lock)

| Panel | Threads | Extrude, ms/panel | Revolve, ms/panel | Loft, ms/panel | Cylinder and cut, ms/panel | Facade build, s |
|---|---:|---:|---:|---:|---:|---:|
| Solid slab | 1 | 0.2898 | 0.1968 | 3.3515 | — | 38.406 |
| Solid slab | 8 | 0.3663 | 0.2490 | 4.2160 | — | 6.766 |
| Slab cut with a cylinder | 8 | 1.6765 | 0.2414 | 4.0108 | 198.1957 | 255.205 |

The separate box probe in that log measures a single slab with a profile hole. The archive contains no profile-hole operation total over the 10,000-panel facade.

## Whole-facade controls on the MSVC workstation

Each row uses one thread, mimalloc and 10,000 actual panels. The Arris figures are single builds. The mesh figures are the median of three builds with the individual observations shown. The paths use different profiles and dimensions. These measurements establish whole-build baselines. A comparison of operation timings needs matching panel geometry and timer boundaries. [Kernel runs](workstation-emiliano/panels/arris.jsonl) · [mesh runs](workstation-emiliano/geo-mimalloc.csv) · [machine, allocator and commands](workstation-emiliano/README.md)

| Path | Geometry in that run | Facade build, s | Individual runs, s |
|---|---|---:|---|
| Arris 0.12.0 | Boolean void | 256.157 | 256.157 |
| Arris 0.12.0 | Hole drawn in the extrusion profile | 18.626 | 18.626 |
| Mesh at `f3901009` | No void | 0.57 | 0.56, 0.57, 1.11 |
| Mesh at `f3901009` | With void | 2.16 | 1.95, 2.16, 4.41 |

## Reading a new Arris run

The `panels` binary in `arris12-t` reports elapsed nanoseconds summed over successful panels and the compiled allocator. The profile-hole measurement includes making the hole and extruding the slab. The boolean measurement includes making the cylinder and subtracting it from the already built slab. Revolve and loft include constructing their input profiles. Tessellation is timed separately. Run `python3 harness/panel_operations.py <stdout-file>` to obtain mean milliseconds per panel. The reader rejects partial builds and missing operation samples.

## Running the matched facade

`mesh-t` calls the production `MeshKernel` at the same revision as the historical mesh benchmark. The mesh and Arris executables import the same 10,000 sets of dimensions. Each builds an L slab, a revolved ring and a ruled square-to-circle loft. Variant `b` creates a through-cylinder and subtracts it. Variant `c` extrudes the L with a circular hole in its profile. The mesh uses the pinned product's 32 segments per turn. The Arris operation timings end when each B-rep body has been built. Mesh construction includes the triangles made by its operations. [Shared dimensions](../harness/facade.rs) · [mesh calls and geometry controls](../mesh-t/src/bin/mesh_panels.rs) · [Arris calls](../arris12-t/src/bin/panels.rs)

Build both release binaries with the same allocator. With the default features, both select the system allocator. Run the mesh geometry test before measuring the variants. On ADE the project runner owns the native slot and target directory.

```sh
cargo test --locked --release --manifest-path mesh-t/Cargo.toml --bin mesh_panels
cargo build --locked --release --manifest-path mesh-t/Cargo.toml --bin mesh_panels
cargo build --locked --release --manifest-path arris12-t/Cargo.toml --bin panels
```

For a pair of observations, run each binary once with the same arguments, for example `c 10000 8`. Capture each process's standard output and pass its file to `harness/panel_operations.py`. Record release revision, machine, allocator, thread count and the whole-build wall time with the individual operation means.
