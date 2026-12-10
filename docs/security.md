# ByteCraft security plan

Inputs, archives, filenames, image resources, and document contents are untrusted. The desktop bridge accepts allowlisted typed operations and grants only necessary filesystem capabilities. Each subprocess adapter uses discrete arguments and controlled paths. Establish timeouts, bounded output capture, process-tree cancellation, and explicit handling of native tools that may load remote resources. Conversion defaults to offline behavior.

Stage files in unique job-owned directories. Bound decompressed bytes, entry count, recursion, image size, and job concurrency. Resolve archive paths against a controlled root and reject absolute paths, traversal, unsafe links, and special entries. Publish only validated output and handle collisions atomically. Clean up app-owned stale staging directories with path and ownership checks.

Keep passwords out of logs and history and use protected input mechanisms supported by the engine. Redact sensitive paths and restrict diagnostic length. Preserve originals by default. Security and release review must cover malformed inputs, external-resource loading, exit and cancellation behavior, and cross-platform filename semantics.
