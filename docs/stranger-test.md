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

Last run: 2026-12-01

Result of that run, the first, on version 0.1.0 at `2eb2a64` before any tag: the stranger reached a
passing build, 41 unit tests and 2 documentation tests, the three bare-metal builds, all 10 Kani
proofs in about a minute at `-j 3`, one falsification patch failing its harness as it should, the
minimum Rust version, and a program of its own against the crate, without opening a source file.
It found no false claim in the README. It found six gaps there (no Kani install, no proof time, no
falsification or single-harness command, no `rustup target add`, no word on `fuzz/`, and
`bridge_buses` missing from what the crate decodes) and eight in the rustdoc, which the same pull
request fills. Four questions about the interface stay open. The test passes. The full record is in
[the run appendix](stranger-test-run-2026-12-01.md).
