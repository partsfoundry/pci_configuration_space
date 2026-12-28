# The stranger cadence

The release's whole claim is that a stranger, given this repository and nothing else, can build
the crate and run its proofs from the README alone. A real agent runs that check on a
cadence, and the weekly `stranger cadence` job fails when the
last run is past 28 days.

What a run is:

1. Clone the repository fresh.
2. Follow the README and nothing else: build, test, and run the proofs.
   The README must name the build and test commands (with any feature a test target needs), the
   bare-metal build with `rustup target add`, the Kani install before the first `cargo kani`, how
   long the proofs take and how to run one harness, what a passing run prints that looks alarming,
   how to run and revert one falsification patch, and how to check the minimum Rust version.
   Each one it lacks is a finding.
3. Note every place the README lied, omitted, or assumed. Those are findings against the README,
   not against the stranger.
4. Record the date on the line below.

Last run: 2026-12-28

Result of that run: the stranger reached a passing build, the tests with the `simulator` feature,
the three bare-metal builds, all 22 Kani proofs, one falsification patch, the minimum Rust version
and both fuzz targets on `main` at `1f0a6ad`. The proofs took 475 seconds sequentially and 186
seconds at `-j 3`. The run found 18 statements and gaps in the README and the documents: 17 are on
the cleanup issue [#95](https://github.com/partsfoundry/pci_configuration_space/issues/95), and this
file corrects the stale sentence about open questions from the earlier result below. The full record
is [the run report](stranger-test-runs/2026-12-28.md).

An earlier run, on version 0.1.0 at `2eb2a64` before any tag, reached a passing build, 41 unit tests
and 2 documentation tests, the three bare-metal builds, all 10 Kani proofs in about a minute at
`-j 3`, one falsification patch, the minimum Rust version and a program of its own. It found no
false claim in the README. It found six gaps there and eight in the rustdoc, which the same pull
request filled. The full record is in [the earlier appendix](stranger-test-run-2026-12-01.md).
