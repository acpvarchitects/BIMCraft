# K1 kernel checks on the server

## Solidcore full revolution

A four-edge rectangle extends from x = −100 to +300 mm and z = 0 to 500 mm.
Revolving it around its vertical axis sweeps out a solid cylinder. The analytic
volume is π × 300² × 500 mm³. Changing only the left edge gives two controls.

| Left edge | Swept volume (mm³) | Returned volume (mm³) |
| ---: | ---: | ---: |
| +100 mm | 125663706.14359173 | 125663706.14359176 |
| 0 mm | 141371669.41154069 | 141371669.41154075 |
| −100 mm | 141371669.41154069 | 125663706.14359178 |

The crossing loses 15707963.26794891 mm³, the volume of a radius-100 mm bore.
The 43-case suite specifies a refusal for 1d. The [standalone example](../../sc-main-t/examples/revolve_axis.rs)
checks both controls, then exits successfully if the kernel refuses the crossing.
It exits with an error on an accepted crossing and prints the analytic difference.
A kernel that explicitly supports a correct crossing would require a change to that
benchmark expectation.

The example ran on Linux with three Solidcore commits.

- `a60ac806bea3312ae4dea1c9460c6988efbbfc66` (original bench pin)
- `7cd096dbf4abb4ddd9216f332478d2de38965c72`
- `8883b4ddcad622b638e0f2d864ff8cf4ad90dee0` (main as checked on 30 November)

All three runs exited 1 and emitted identical output. Combined stdout and stderr
have SHA-256 `a1c93cf51e235bc4b130780855215b720bd57d689f5a060f55de429523db0f44`.
The original [server](../server-hardcases/sc-main.jsonl) and
[Windows](../workstation-1/hardcases/sc-main.jsonl) records agree on
the volumes for 1c and 1d. To run the standalone check at the historical pin, use the bench manifest.

```sh
cargo run --locked --manifest-path sc-main-t/Cargo.toml --example revolve_axis
```

## Arris release comparison

The original 43 operations have one result each on [server](../server-hardcases/arris.jsonl)
and [Windows](../workstation-1/hardcases/arris.jsonl) for Arris 0.12.0.
On both machines the [benchmark classifier](../../harness/hardcases.py) records
26 accepted operations, 16 geometric refusals and one deadline. Case 5d, a
fillet between NURBS faces, reached the 90 s wall budget. Total elapsed time
including process cleanup was 90.358 s on the server and 90.077 s on Windows. The
last progress messages reported that constructing the loft and measuring its
volume took 1.739 s and 1.122 s respectively. No geometry reply was recorded
before either deadline. The elapsed time beyond the cutoff is unknown.

The [full 0.12.1 server run](arris-0.12.1.jsonl) classified all 43 cases the same
way as 0.12.0. Case 5d reached 90.423 s elapsed with 162 MiB peak RSS. The
loft and volume checkpoint took 1.6185 s. The harness terminated the process
at its deadline without receiving a geometry reply.

The [0.13.0 server run](arris-0.13.0.jsonl) also classified all 43 cases the same
way as 0.12.0 and 0.12.1. Outcomes, refusal messages, volumes, face counts and
validity match 0.12.1 case by case. Case 5d reached 90.548 s elapsed with 162 MiB
peak RSS. The loft and volume checkpoint took 0.6993 s. The harness again
terminated the process at its deadline without receiving a geometry reply.
Two labels in that record are stale. Each line has `kernel` set to `arris`, and its
`stdout` says `arris 0.12.0`, because the run kept the runner name and the
hard-coded label in `src/bin/hardcases.rs`. The resolved lockfile pins all eight
Arris crates at 0.13.0, and the record is committed as it was produced.

| Release and host | Accepted | Refused | Timed out | Wrong geometry or crash |
| --- | ---: | ---: | ---: | ---: |
| 0.12.0, server Linux | 26 | 16 | 1 | 0 |
| 0.12.0, Windows | 26 | 16 | 1 | 0 |
| 0.12.1, server Linux | 26 | 16 | 1 | 0 |
| 0.13.0, server Linux | 26 | 16 | 1 | 0 |

### Reproducing the release comparison

On x86_64 Linux with rustc 1.100.0, copy the existing `arris12-t` crate, including
its lockfile. In that copy change the Arris dependency from `=0.12.0` to
`=0.12.1` and the version label in `src/bin/hardcases.rs` to `arris 0.12.1`.
Run `cargo update -p arris --precise 0.12.1` in the copy, then build the
hardcases binary with `cargo build --release --locked --bin hardcases`.
The original run used the system allocator and a separate binary name in the
shared build folder. The release updated eight Arris crates. The other 50
locked package entries were identical. Case geometry, tolerances, order,
classifier, and the 90 s wall and 96 GiB address-space limits were identical.

From the bench root, point the existing runner at the directory containing the
release binary named `hardcases`. Use a fresh results directory for each run
because the runner appends records.

```sh
BENCH_RESULTS="$results_dir" BENCH_LOGS="$log_dir" \
  python3 harness/run.py arris-0.12.1 "$bin_dir" harness/suites/arris-hard.json hard
python3 harness/hardcases.py table "$results_dir/arris-0.12.1.jsonl"
```

The [suite](../../harness/suites/arris-hard.json) has SHA-256
`c4a0e0be03fb573a24ebd2265b9d4caf65c55f702bb763323c5aa5e5c617ab85`.
The resolved lockfile has SHA-256
`903267f0b4ec86e84b7eac92578563c328e1a3a248f1e888cccd3af68e5c5bcd`.

For 0.13.0, use `=0.13.0` and `cargo update -p arris --precise 0.13.0` in the same
steps. Against the bench's 0.12.0 lockfile, only the eight Arris crates changed. The
suite, its order, the classifier and the case source were identical. The resolved
lockfile has SHA-256
`3bc525ce52791e87069d89362ef15508bab3496510c345feb6b3d02854f5df0e`.
