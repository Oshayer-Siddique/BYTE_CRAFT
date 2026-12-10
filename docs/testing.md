# ByteCraft testing plan

Run Rust formatting, Clippy with warnings denied, and workspace tests. Run frontend lint, type checking, tests, and a static production build. Use end-to-end coverage for file selection, job submission, cancellation, error rendering, and output opening. Run native Linux and Windows CI with capability checks for each required engine.

Generate redistributable fixtures for tiny, usual, unusual, corrupt, encrypted and large inputs. Cover Unicode filenames, spaces, existing outputs, multi-input jobs and resource exhaustion. Generate large fixtures on demand. Exercise subprocess cancellation and ensure partial output cannot reach the final destination.

Reopen real results and verify expected format and operation-specific invariants. For PDF, cover page geometry, count, rendering, selectable text, links, forms, encryption, unchanged source bytes, and repeated or damaged resources. For compression, measure bytes saved, wall time, and peak memory, and compare lossless decoded samples where re-encoding occurs. For release, install and run on clean Windows and Linux systems and report any skipped cases or missing capabilities.
