# ADR-0010: Server technology baseline

Status: proposed

## Context

Arc Hub is the only part of the suite that runs as a server ([ADR-0001](0001-single-binary-server.md)),
stores metadata and file content in two different places ([ADR-0002](0002-postgresql-and-blob-storage.md))
and answers with HTML as well as JSON ([ADR-0003](0003-server-rendered-web-client.md)). The
third-party crates that make this possible have to be chosen once, pinned in one place, and checked
against the suite's license allowlist before any crate depends on them.

The forces at play:

- The wire behavior is already fixed by [api.md](../architecture/api.md): tus 1.0 uploads at
  `/api/v1/uploads`, `ETag` with `If-Match`, `Idempotency-Key`, downloads that can redirect to a
  presigned storage URL, and events written through a transactional outbox.
- The operational surface is fixed by [deployment.md](../architecture/deployment.md):
  `/health/live`, `/health/ready`, `/version`, an OpenMetrics endpoint behind a token or a network
  restriction, structured JSON logs, OpenTelemetry traces exported over OTLP when configured, and
  migrations embedded in the binary and applied by `arc-hub-admin migrate`, forward-only, expand
  then contract.
- HB-OPS-008 and HB-OPS-019 in
  [26-operations.md](../product/capabilities/26-operations.md) forbid an outbound connection unless
  an administrator configured it. Every exporter, identity provider and relay below is therefore
  opt-in and off in a fresh installation.
- The [dependency policy](https://github.com/ACKaraca/arc-suite/blob/main/docs/engineering/dependency-policy.md)
  allows only listed licenses, requires a health review, a seven-day cooldown on new releases, and
  a maintainer's approval for every dependency. The
  [technology baseline](https://github.com/ACKaraca/arc-core/blob/main/docs/architecture/technology-baseline.md)
  of `arc-core` already names a server row (`axum`, `sqlx` with PostgreSQL, `object_store`,
  `openidconnect`, WebSocket) as ADOPT, without versions and without a statement about migrations,
  metrics or resumable uploads. This record supplies the versions, the feature choices and the
  missing pieces for this repository, and leaves the name-level row in `arc-core` unchanged.
- The repository is in its design phase: there is no workspace, so nothing here can be compiled,
  and `cargo deny` cannot yet check a transitive closure. The first build is where the closure, the
  `unsafe` use and the build scripts of the chosen crates are verified (policy step 3).

## Decision

This record is a proposal. **The status is `proposed` on purpose**: choosing these crates spends
maintenance budget and adds review obligations, so the ruling is the maintainer's, taken by marking
this file `accepted` and by the first manifest that pins the versions. Until that ruling exists the
dependencies are added to no manifest; issue #2 and its draft pull request #16 wait on it.

Status words follow the `arc-core` baseline: **ADOPT** (used directly), **WRAP** (used only behind
an Arc-owned API so that it can be replaced), **BUILD** (Arc-owned implementation).

| Concern | Proposed | Status |
|---|---|---|
| HTTP framework and runtime | `axum` 0.8.9, `tower` 0.5.3, `tower-http` 0.7.1, `hyper` 1.13.0, `tokio` 1.54.1 | ADOPT |
| TLS | `rustls` 0.23.46 with the `ring` 0.17.14 provider | ADOPT |
| PostgreSQL driver and migrations | `sqlx` 0.9.1 with the embedded migrator; `sqlx-cli` 0.9.1 as a development tool only | ADOPT |
| Blob and S3-compatible storage | `object_store` 0.14.2 | WRAP |
| Logs, traces and metrics | `tracing` 0.1.44, `tracing-subscriber` 0.3.23, `metrics` 0.24.6, `metrics-exporter-prometheus` 0.18.3; `opentelemetry` and `opentelemetry-otlp` 0.33.1 behind an opt-in feature | ADOPT |
| OpenID Connect sign-in | `openidconnect` 4.1.0 over `oauth2` 5.0.0 and `reqwest` 0.13.5, `jsonwebtoken` 12.0.0 | ADOPT |
| Resumable uploads (tus 1.0) | Arc-owned implementation in `arc-hub-http` | BUILD |

How an implementer applies this once it is accepted:

- Versions are pinned once, in this repository's `Cargo.toml` under `[workspace.dependencies]`,
  together with the feature lists named in the sections below. Default features stay off unless a
  section says otherwise, so an upstream default cannot pull in a license outside the allowlist.
- Visibility is narrow: only `arc-hub-store` names `sqlx` and `object_store`, only `arc-hub-http`
  and `arc-hub-web` name `axum`, and the domain crates name neither, as the repository invariants
  already require.
- Metrics are exposed on the OpenMetrics endpoint named in `deployment.md`, protected by a token or
  a network restriction. The OTLP exporter, the OIDC provider and the SMTP relay start only when
  the configuration names them (HB-OPS-008).
- The first lock file is where `cargo deny` (licenses, sources, duplicate versions) and
  `cargo audit` (advisories) run, in the CI definition this record is delivered with.

## How the candidates were checked

Every version and every license below was read from the crates.io API on 2026-11-30: the newest
stable release, and the SPDX license expression that the crate itself declares. The allowlist column
applies the table in the dependency policy. Recent-download counts and release dates are the health
evidence; maintenance activity, maintainer count, `unsafe` use, build scripts and the transitive
count are re-checked when the crate is added, as policy step 3 asks, because crate metadata cannot
answer them.

No candidate below carries a license outside the allowlist, so this record asks for no exception.
Two expressions need care: `MIT AND Apache-2.0` (`metrics-exporter-prometheus`) and
`MIT AND BSD-3-Clause` (`matchit`, pulled in by `axum`) are conjunctions, so both parts must be on
the allowlist, and both are.

## 1. HTTP framework and runtime

`axum` is the server's HTTP layer, with `tower` for middleware, `tower-http` for the middleware that
must not be hand-written (request identifiers, tracing, body limits, timeouts, compression, panic
containment), and `tokio` as the runtime. `arc-core` already names `axum` for the server, and
`arc-hub-api` shares request and response types with it.

| Candidate | Version | License | Allowlist | Outcome | Reason |
|---|---|---|---|---|---|
| `axum` | 0.8.9 | MIT | Yes | Proposed | Same framework the `arc-core` baseline names; runs on `tower` middleware and on `hyper` 1.x, and serves JSON and form posts from one router, which [ADR-0003](0003-server-rendered-web-client.md) requires. |
| `actix-web` | 4.20.0 | MIT OR Apache-2.0 | Yes | Not proposed | Brings its own actor runtime and its own middleware traits; the suite would then maintain two HTTP idioms, and the baseline row already names `axum`. |
| `poem` | 3.1.12 | MIT OR Apache-2.0 | Yes | Not proposed | Comparable feature set, smaller ecosystem of middleware and examples, and again a second idiom next to a baseline that already names one framework. |
| `hyper` alone | 1.13.0 | MIT | Yes | Not proposed | Routing, extractors, form decoding and error mapping are then Arc code that has to be reviewed and tested; `axum` is the thin layer over `hyper` that already does it. |
| `warp` | 0.4.4 | MIT | Yes | Not proposed | Filter-combinator style, and its release activity is well below the other candidates. |
| `tower-http` | 0.7.1 | MIT | Yes | Proposed | The middleware `deployment.md` implies: request identifier, tracing span, body limit, timeout, compression, panic containment. |
| `tokio` | 1.54.1 | MIT | Yes | Proposed | The runtime `hyper` and `sqlx` already require; features `rt-multi-thread`, `macros`, `net`, `signal`, `sync`, `time`, `fs`. |

Proposed features: `axum` with `http1`, `http2`, `json`, `form`, `tokio`, `matched-path` and default
features off; `tower-http` with `trace`, `catch-panic`, `limit`, `timeout`, `request-id`,
`compression-br` and `compression-gzip`.

## 2. TLS

`rustls` terminates TLS in process, with the `ring` cryptographic provider: no system OpenSSL, so the
binary is the same on every Linux distribution and on the Windows and macOS evaluation builds
(HB-OPS-001), and `ring` is audited and permissively licensed.

| Candidate | Version | License | Allowlist | Outcome | Reason |
|---|---|---|---|---|---|
| `rustls` with `ring` | 0.23.46 / 0.17.14 | Apache-2.0 OR ISC OR MIT; Apache-2.0 AND ISC | Yes | Proposed | Pure Rust TLS with no system library; `ring` is the provider with the widest deployment. |
| `aws-lc-rs` provider | 1.19.0 | ISC AND (Apache-2.0 OR ISC) | Yes | Not proposed | Also allowed, but builds a sizeable C library through a build script, which lengthens builds and complicates reproducible cross-compilation. |
| Platform TLS (`native-tls` over OpenSSL) | 0.2.18 | MIT OR Apache-2.0 | Yes | Not proposed | A shipped server would then depend on the host's OpenSSL version and its advisories, which contradicts a single self-contained binary. |
| Termination only in a reverse proxy | n/a | n/a | n/a | Not proposed | The deployment documentation offers it as an option, but HB-OPS-006 makes in-process termination a requirement for small installations with no proxy. |

`axum-server` 0.9.2 (MIT, allowlist) is the option if the TLS handshake stays in `axum`'s own server;
it is not in the summary table above because whether `axum::serve` over a `rustls` acceptor or
`axum-server` is used is an implementation detail of `arc-hub-http`, not a dependency decision.
Automatic certificate issuance (ACME, HB-OPS-006) is a separate proposal.

## 3. PostgreSQL driver and migrations

`sqlx` 0.9.1 with asynchronous PostgreSQL, its embedded migrator, and compile-time checked queries.
The migrator is what "embedded, ordered and forward-only" in `deployment.md` and HB-OPS-009 ask for:
the migration files live in `arc-hub-store`, are compiled into the binary, are applied by
`arc-hub-admin migrate`, and carry a checksum so an edited migration is refused instead of silently
diverging.

| Candidate | Version | License | Allowlist | Outcome | Reason |
|---|---|---|---|---|---|
| `sqlx` | 0.9.1 | MIT OR Apache-2.0 | Yes | Proposed | Async, PostgreSQL-specific SQL with a migration table, checksums and an advisory lock; the name-level baseline row already names it. |
| `diesel` with `diesel_migrations` | 2.4.0 | MIT OR Apache-2.0 | Yes | Not proposed | Synchronous, which needs a blocking pool next to `tokio`, and its migration runner has no checksum of an already applied migration. |
| `tokio-postgres` with `deadpool-postgres` | 0.7.18 / 0.14.2 | MIT OR Apache-2.0 | Yes | Not proposed | Good driver, but it leaves pooling, typed decoding, migrations and the compile-time check to Arc code. |
| `refinery` | 0.10.0 | MIT, with `refinery-core` under MIT OR Apache-2.0 | Yes | Not proposed | A second migration concept beside the driver's own, and it embeds migrations through `include_dir` rather than through the driver it migrates. |
| Arc-owned migrator over raw statements | n/a | n/a | n/a | Not proposed | The forward-only requirement is met by the driver's own ordered, checksummed migrator; a reimplementation adds the one piece of migration code that must never be wrong. |

Proposed features: `sqlx` with `runtime-tokio`, `tls-rustls-ring`, `postgres`, `uuid`, `time`,
`json`, `migrate` and `macros`, and default features off. The `macros` feature means `query!` and
`query_as!` need either a database at build time or committed `.sqlx` offline metadata; the CI
definition delivered with this record assumes the second, so a clean checkout builds without a
database while a database appears only in the migration job. If the maintainer prefers runtime
queries, `macros` is dropped and the `.sqlx` directory disappears with it; the rest of the decision
is unchanged.

`sqlx-cli` 0.9.1 (MIT OR Apache-2.0, allowlist) is used as a development tool to create and run
migrations by hand and in CI. It is a separate executable, is never linked into the server and is
not shipped.

## 4. Blob storage and S3-compatible clients

`object_store` 0.14.2 behind `arc-hub-store`'s blob API. One crate covers exactly the two locations
[ADR-0002](0002-postgresql-and-blob-storage.md) allows — a local filesystem path and any
S3-compatible bucket — with one interface for conditional writes, range reads, listing and presigned
URLs, which is what the download redirect in `api.md` needs.

| Candidate | Version | License | Allowlist | Outcome | Reason |
|---|---|---|---|---|---|
| `object_store` | 0.14.2 | MIT/Apache-2.0 | Yes | Proposed | Filesystem and S3 behind one trait, maintained in the Apache Arrow project, presigned URLs, and already the crate the `arc-core` baseline names for the server. |
| `aws-sdk-s3` | 1.163.0 | Apache-2.0 | Yes | Not proposed | Official and complete, but a very large dependency set, a weekly release train, and no filesystem backend, so the local installation needs a second code path. |
| `rust-s3` | 0.38.0 | MIT | Yes | Not proposed | One-maintainer project; presigned URLs and multipart handling are less complete, and the same second code path for local files applies. |
| `opendal` | 0.59.5 | Apache-2.0 | Yes | Not proposed | Broader service coverage than Arc needs, and its abstraction is larger than the two backends in ADR-0002 justify. |
| Arc-owned filesystem store plus a hand-written S3 signer | n/a | n/a | n/a | Not proposed | Signature version 4, multipart, retries and conditional requests are exactly the code that should not be hand-written and security-reviewed twice. |

Proposed features: `object_store` with `aws` and `fs`, default features off; the second one is what
provides the local filesystem backend a single-node installation uses. Its declared license string
`MIT/Apache-2.0` is not a canonical SPDX expression but denotes a choice between the two, and both
are on the allowlist. The **WRAP** status means no `object_store` type appears in a public signature
outside `arc-hub-store`, so a replacement stays a change in one crate.

## 5. Logs, traces and metrics

`tracing` and `tracing-subscriber` write the JSON log lines `deployment.md` specifies, `metrics`
with `metrics-exporter-prometheus` serve the OpenMetrics endpoint (HB-OPS-018), and
`tracing-opentelemetry` with `opentelemetry-otlp` 0.33.1 exports spans over OTLP only when an
administrator configured an endpoint (HB-OPS-019, HB-OPS-008).

| Candidate | Version | License | Allowlist | Outcome | Reason |
|---|---|---|---|---|---|
| `tracing`, `tracing-subscriber` | 0.1.44 / 0.3.23 | MIT | Yes | Proposed | The suite's logging facade; features `env-filter`, `fmt` and `json` give structured logs with a request, organization and principal identifier. |
| `metrics` with `metrics-exporter-prometheus` | 0.24.6 / 0.18.3 | MIT; MIT AND Apache-2.0 | Yes | Proposed | A facade the domain crates can name without a backend, and a Prometheus or OpenMetrics text endpoint with a histogram implementation, which is the format HB-OPS-018 asks for. |
| `prometheus` | 0.14.0 | Apache-2.0 | Yes | Not proposed | A second metrics concept beside the facade; its own registry is passed around explicitly, which spreads the monitoring dependency into the domain crates. |
| `opentelemetry` alone, without `tracing` | 0.33.1 | Apache-2.0 | Yes | Not proposed | The API is a second instrumentation front end next to the one the suite already uses; the bridge crate makes `tracing` the single call site. |
| Arc-owned metrics rendering | n/a | n/a | n/a | Not proposed | OpenMetrics text with histograms and labels is small, but a well-tested exporter already exists and the code would only save one crate. |
| A hosted metrics or log service | n/a | n/a | n/a | Not proposed | HB-OPS-008 forbids an outbound connection that an administrator did not configure, and a self-hosted server must not require an account anywhere. |

Proposed features: `tracing-subscriber` with `env-filter`, `fmt` and `json` and default features off,
which deliberately differs from the `arc-core` desktop pin that keeps `json` off — the two
workspaces pin their own feature sets. The Prometheus exporter is installed as a recorder
without its own HTTP listener, so the metrics endpoint stays an Arc route and carries the token
or network restriction HB-OPS-018 names. The OTLP exporter sits behind a disabled-by-default
cargo feature of `apps/arc-hub`.

## 6. OpenID Connect sign-in

`openidconnect` validates provider discovery documents, authorization code flows, ID tokens and
token refresh; `oauth2` supplies the protocol layer and `reqwest` the HTTP client, with the
`rustls`-based TLS features so that no OpenSSL is linked. `jsonwebtoken` signs and verifies Arc's own
short-lived tokens, for example the scoped tokens that extensions and job runs receive.

| Candidate | Version | License | Allowlist | Outcome | Reason |
|---|---|---|---|---|---|
| `openidconnect` with `oauth2`, `reqwest`, `jsonwebtoken` | 4.1.0 / 5.0.0 / 0.13.5 / 12.0.0 | MIT; MIT OR Apache-2.0; MIT OR Apache-2.0; MIT | Yes | Proposed | Maintained, strict about ID token validation, and the crate the `arc-core` baseline names; the pieces sit in one dependency family. |
| `oxide-auth` | 0.6.1 | MIT OR Apache-2.0 | Yes | Not proposed | Aimed at building an authorization server; its last release is from 2024 and it does not validate a provider's ID token, so the harder half stays Arc code. |
| Arc-owned OIDC client over `reqwest` and `jsonwebtoken` | n/a | n/a | n/a | Not proposed | Discovery, nonce and state handling, key rotation, `at_hash` and clock skew are security-critical and already solved; the risk of a subtle mistake is higher than the cost of the crate. |
| `jwt-simple`, `jsonwebtoken` alone | 0.15.1 / 12.0.0 | ISC; MIT | Yes | Not proposed | Verifies a token it is handed but does not speak OIDC: discovery, code exchange and metadata would still be Arc code. |
| SAML federation | n/a | n/a | n/a | Not proposed here | `deployment.md` lists it beside OIDC, but it is a second federation protocol with its own crate trade-offs and issue #2 does not need it; it gets its own proposal. |

Proposed features: `openidconnect` with `reqwest` and `rustls-tls`, `reqwest` itself with `rustls` and
default features off (its defaults select the platform TLS library), `jsonwebtoken` with `rust_crypto`
and default features off. Arc's own access tokens are opaque random values stored as hashes, as
`security.md` requires, so revoking a session needs no key rotation; the OAuth endpoints that issue
them for MCP, openCDE and BCF clients are Arc-owned code and are described where those interfaces
are specified.

## 7. Resumable uploads (tus 1.0)

**Build.** `api.md` fixes tus 1.0 at `/api/v1/uploads`, and the repository invariants require the
blob to be written and its digest verified before the version that references it commits, plus a
seven-day grace period before an unreferenced upload is collected (HB-OPS-015). The core protocol is
small — creation with length and metadata, offset reporting, offset-checked append, termination, and
expiry — and each of those steps has to call Arc's own blob writer anyway.

| Candidate | Version | License | Allowlist | Outcome | Reason |
|---|---|---|---|---|---|
| Arc-owned core protocol in `arc-hub-http` | n/a | n/a | n/a | Proposed | Small and fully specified; the offset check, the digest of the incoming stream and the pre-commit blob write are Arc logic that a library would have to expose as hooks. |
| `tus` | 1.0.0 | MIT | Yes | Not proposed | Last release in 2023 and about sixty recent downloads; unmaintained, and its abstractions predate `hyper` 1 and `axum`. |
| `tus-axum` with `tus-protocol` | 0.1.0 / 0.1.0 | MIT OR Apache-2.0 | Yes | Not proposed | A 0.1 release with fewer than two thousand recent downloads; too young to carry the upload path of a records system. |
| `fileloft-core` with `fileloft-axum` | 0.3.0 / 0.3.0 | MIT | Yes | Not proposed | Same objection: a young, single-project crate in the path that must never lose an upload. |
| `tusd` as a separate process | v2 | MIT | Yes (out of process) | Not proposed | Introduces a second stateful service and a second place where an upload can expire, against HB-OPS-003's minimal dependency set. |

Revisit this once a maintained Rust tus crate reaches 1.0 with the core protocol, a license on the
allowlist and an API that can write through Arc's blob store.

## Consequences

- The whole proposed set is on the allowlist, so acceptance adds no license exception, and the
  `arc-core` baseline row that names the server crates stays true.
- Issue #2 stops being blocked on a dependency decision; `crates/` can be created, and the CI
  definition delivered with this record starts doing work as soon as `Cargo.toml` exists.
- Approving a set of this size is a real review: `sqlx` 0.x, `object_store` 0.x and `openidconnect`
  4.x are pre-1.0 or freshly major, so their API churn is ours to absorb. The mitigation is the
  narrow visibility rule above.
- `axum`, `sqlx` and `object_store` are compile-time heavy; a first cold build of the full server
  will take minutes. `Swatinem/rust-cache` in CI and `cargo nextest` keep it manageable.
- Rust TLS with `ring` means no system library to match across platforms, at the cost of an
  implementation that must be updated for advisories like any other dependency.
- The tus implementation is Arc code that needs its own tests: offset conflict, expiry, termination,
  a truncated stream and a digest mismatch.
- Compile-time checked SQL means the `.sqlx` offline metadata is committed and updated when a query
  changes; forgetting it fails the build rather than the deployment, which is the intent.

## Alternatives considered

- **One framework-agnostic server crate**: a hyper service with Arc-owned routing. It removes one
  dependency and adds routing, extractors and error mapping to review; not proposed.
- **A synchronous database layer** (`diesel`, `r2d2`): simpler to reason about, but a blocking pool
  inside an async server is a latency and backpressure risk that the asynchronous driver avoids.
- **An external object-storage SDK per backend** (`aws-sdk-s3` plus a local implementation): more
  official per backend, two code paths for one blob API, and a large dependency set for a
  self-hosted product that must stay small.
- **Reducing the observability stack to logs only** for the first milestone: smaller, but HB-OPS-018
  and the alert rules in `deployment.md` are tier-1 requirements of the same milestone.
- **A different database or broker**: excluded by [ADR-0002](0002-postgresql-and-blob-storage.md)
  before this record, and not reopened here.

## Reopen when

- An accepted crate loses its license position, changes owner, or goes a year without a release.
- `sqlx` drops compile-time checked queries or its embedded forward-only migrator, or moves off
  PostgreSQL support that `deployment.md` relies on.
- `object_store` loses presigned URLs, range reads or the filesystem backend, or its release cadence
  stops tracking `hyper` and `tokio`.
- A maintained Rust tus crate reaches 1.0 with a license on the allowlist and an API that writes
  through an Arc callback.
- The metrics the documentation names (queue depth and age per job kind, storage latency, pool
  usage) cannot be expressed in the facade without unbounded label cardinality.
- An identity provider in real use needs a metadata or token quirk that `openidconnect` refuses.
