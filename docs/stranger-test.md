# The stranger cadence

The release's whole claim is that a stranger, given this repository and nothing else, can build
the crate and run its proofs from the README alone. An agent with no prior knowledge of the project runs that check on a
cadence, and the weekly `stranger cadence` job fails when the
last run is past 28 days.

What a run is:

1. Start from nothing: a fresh agent with no memory, instructions or other context about the project,
   on a clean stock Ubuntu host, cloning the repository from GitHub. It reads only what a stranger
   finds: this repository, the pages it links to, its public issues, crates.io and docs.rs.
2. Follow the README and nothing else: build, test, and run the proofs.
   The README must name the build and test commands (with any feature a test target needs), the
   bare-metal build with `rustup target add`, the Kani install before the first `cargo kani`, how
   long the proofs take and how to run one harness, what a passing run prints that looks alarming,
   how to run and revert one falsification patch, and how to check the minimum Rust version.
   Each one it lacks is a finding.
3. Note every place the README lied, omitted, or assumed. Those are findings against the README,
   not against the stranger.
4. Commit the agent's report unchanged as `docs/stranger-test-runs/YYYY-MM-DD.md`, record its date
   on the line below, and add a paragraph after that line that begins `Result of that run:`, states
   the outcome in a sentence and links the report. Each finding becomes an issue only when it
   gives a wrong result, is a security matter or blocks other work, and otherwise goes on the
   repository's cleanup issue, the one open issue titled `Cleanup: small findings` (open it if
   there is none). Report a vulnerability privately, as `SECURITY.md` says, never in a public
   issue; when the report describes one, record the date now, and commit and link the report only
   after a release carries the fix, or after the default branch does when the crate has no release.
   Link each public issue from that paragraph. The report sits in its own folder because
   the prose gates read `docs/*.md` only, and the vocabulary, spelling, service-model and link
   checks of `check / standalone` skip a report of that name there; a report kept unchanged is not
   written to pass them.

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
