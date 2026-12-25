# AGENTS.md — RustStack Engineering & Agent Guide

This document provides repository architecture, toolchain requirements, performance invariants, and workflow conventions for AI coding agents and human contributors working on **RustStack**.

---

## 1. Project Overview

**RustStack** is a single-binary, pure-Rust, in-memory local AWS cloud emulator supporting **37 AWS services** behind a unified gateway on port `4566` (`AWS_ENDPOINT_URL=http://localhost:4566`). It is designed as an ultra-fast, lightweight alternative to LocalStack / Moto for local development, Testcontainers, and GitHub Actions CI.

### Core Performance & Footprint Invariants
Always protect these headline characteristics when making changes:
- **Idle RSS**: ~2.2 MiB (avoid global allocators or eager pre-allocations that bloat baseline RSS).
- **Binary & Container Size**: ~14.6 MB stripped static binary (6.2 MB `.tar.gz`; ~7.9 MB with `--no-default-features --features core`; ~6.4 MB with `--no-default-features --features s3`) / ~38 MB distroless Docker image (`gcr.io/distroless/cc-debian12`).
- **Startup Time**: ~230 ms container cold start.
- **Hot-Path Latency**: Sub-10 µs p95 for core in-memory operations (S3, DynamoDB, SQS, STS, SSM, IAM, KMS, etc.).

---

## 2. Toolchain & Cargo Configuration

- **Rust Version**: **1.101.0**, pinned in `rust-toolchain.toml`, declared as `rust-version = "1.101.0"` in `Cargo.toml`, and enforced across all GitHub Actions workflows (`dtolnay/rust-toolchain@1.101.0` and `houseabsolute/actions-rust-cross@v1` with `toolchain: "1.101.0"`).
- **Per-Function Optimizations & Hardware Intrinsics (Rust 1.101.0)**:
  - Use `#[optimize(speed)]` on hot request-classification, S3 checksum/storage, DynamoDB, and SQS paths, and `#[optimize(size)]` on cold control-plane/CLI/info/error/state-dump handlers (`ruststack-server`).
  - Use `#[inline]` on hot `async fn` entrypoints (`gateway_handler`, service handlers), which Rust 1.101.0 applies to the generated `poll` method.
  - `ruststack-s3/src/checksum.rs` leverages Rust 1.101.0's `#[inline(always)]` + `#[target_feature]` support for hardware-accelerated SSE4.2 (`x86_64`) and ARMv8 CRC (`aarch64`) checksums with runtime feature detection and compile-time Slicing-by-8 fallback.
- **Supply-Chain Cooldown**: `.cargo/config.toml` enables Cargo 1.100+'s `[registry] global-min-publish-age = "3 days"` (RFC 3923) so `cargo update` skips freshly published crate versions until they have aged 3 days on crates.io.
- **Unused Dependency Lints**: Cargo 1.100+ enables `cargo::unused_dependencies`, `cargo::unused_workspace_dependencies`, and `cargo::unused_workspace_package_fields` by default. Keep all workspace and crate `Cargo.toml` manifests warning-free; do not add unused dependencies to leaf crates (especially `ruststack-core`, which unnecessarily serializes parallel crate compilation).
- **Release Profile (`Cargo.toml`)**:
  ```toml
  [profile.release]
  opt-level = 3
  lto = "fat"
  codegen-units = 1
  panic = "abort"
  strip = true
  trim-paths = "all"
  ```
  Full cross-crate LTO (`lto = "fat"`) with `codegen-units = 1` maximizes cross-crate inlining and dead-code elimination across all 39 workspace crates, while Cargo 1.101.0's `trim-paths = "all"` strips embedded absolute host paths for smaller, reproducible binaries.

---

## 3. Repository Layout

```
.
├── Cargo.toml                         # Workspace root (39 crates) + shared dependency versions + release/bench profiles
├── rust-toolchain.toml                # Pinned Rust 1.101.0 toolchain + rustfmt/clippy components
├── .cargo/config.toml                 # Cargo 1.100+ registry min-publish-age cooldown config
├── Dockerfile                         # Minimal distroless image wrapping prebuilt musl binaries (docker-bin/${TARGETARCH}/ruststack)
├── crates/
│   ├── ruststack-core/                # Shared AWS types, Dispatcher (request classification), ChaosEngine, RustStackError
│   ├── ruststack-server/              # CLI + Axum gateway binary (`ruststack`), state dump/load/reset, chaos API, embedded Web Admin UI
│   ├── ruststack-s3/                  # S3 + S3 Express One Zone, aws-chunked decoding, Slicing-by-8 CRC & zero-alloc SHA-1 checksums
│   ├── ruststack-sqs/                 # SQS Standard & FIFO queues, DLQ redrive, long polling
│   ├── ruststack-sns/                 # SNS topics, SQS/HTTP fanout, filter policies
│   ├── ruststack-dynamodb/            # DynamoDB tables, PartiQL/expressions, GSI/LSI, Streams CDC
│   ├── ruststack-<service>/           # 32 additional AWS service crates (eventbridge, ssm, secretsmanager, sts, kms, logs, iam, cloudwatch, ses, kinesis, lambda, cognito, apigateway, route53, stepfunctions, cloudformation, ecr, ecs, ec2, elbv2, bedrock, opensearch, athena, rds, elasticache, redshift, acm, wafv2, organizations, pipes, msk, appsync)
│   ├── ruststack-benchmarks/          # Standalone in-memory performance rating runner (`--service`, `--iterations`, `--format`)
│   └── ruststack-compat-tests/        # Pure Rust end-to-end AWS compatibility integration tests
├── Testcontainers/
│   ├── go-testcontainers/             # Go AWS SDK v2 + Testcontainers integration suite
│   ├── rust-testcontainers/           # Rust Testcontainers integration suite
│   └── rust-measure-alternatives/     # Automated RustStack vs MiniStack vs LocalStack resource & startup profiler
├── docs/                              # GitHub Pages landing site (`docs/index.html`)
└── .github/workflows/                 # CI, Release, Benchmarks, Alternative Comparison, Pages
```

---

## 4. Request Pipeline & Hot-Path Guidelines

1. **Gateway (`crates/ruststack-server/src/app.rs`)**:
   - Control-plane endpoints (`/_ruststack/health`, `/_ruststack/info`, `/_ruststack/state/*`, `/_ruststack/chaos/*`, `/_ruststack/ui/`, `/health`) are handled by explicit Axum routes.
   - All AWS API traffic hits `gateway_handler` (fallback route).
   - **Avoid per-request clones**: Borrow `&parts.method`, `&parts.uri`, `&parts.headers` during classification and chaos checks, then move `parts` and `body_bytes` directly into the target service handler.
   - **Chaos fast path**: Always gate action parsing and `chaos_engine.evaluate(...)` behind `state.chaos_engine.has_active_rules()` (a single lock-free `AtomicBool` check) so zero-rule requests incur no `RwLock` acquisition or query/body parsing.
2. **Dispatcher (`crates/ruststack-core/src/dispatcher.rs`)**:
   - Classifies requests in order: internal paths → `x-amz-target` (O(1) `match` on target prefix) → SigV4 `Authorization` credential scope (zero-alloc `rsplit('/')`) → `Host` virtual-hosting → URL path segments (zero-alloc iterator + `match`) → query `Action=` → form-urlencoded body `Action=` → fallback `AwsService::S3`.
   - Do not introduce `.collect::<Vec<_>>()` or unnecessary `String` allocations in `classify_request`.
3. **S3 Hot Path (`crates/ruststack-s3/`)**:
   - Keep `extract_bucket_and_key` returning borrowed `(Option<&str>, Option<&str>)` and format `request_id` on a stack `[u8; 36]` buffer.
   - `checksum.rs` uses compile-time Slicing-by-8 tables for CRC32/CRC32C/CRC64NVME and zero-allocation streaming block compression (`slice::as_chunks::<64>()`) for SHA-1.
   - In `storage.rs`, avoid cloning `ObjectMetadata` or `BucketNotificationConfig` unnecessarily (e.g., check `notifications.read().is_empty()` before cloning; sort keys before cloning metadata in `list_objects_v2`).

---

## 5. Essential Commands

```bash
# Format check (required by CI)
cargo fmt --all -- --check

# Clippy with warnings denied (required by CI)
RUSTFLAGS="-D warnings" cargo clippy --workspace --all-targets --all-features

# Run all workspace unit & compatibility integration tests
cargo test --workspace --all-targets --all-features

# Run targeted crate tests
cargo test -p ruststack-core -p ruststack-s3 -p ruststack-server

# Build stripped release binary (fat LTO, codegen-units=1, all 37 services)
cargo build --release -p ruststack-server

# Build lean custom binaries via compile-time service feature flags
cargo build --release -p ruststack-server --no-default-features --features core
cargo build --release -p ruststack-server --no-default-features --features s3

# Verify service feature-flag combinations compile cleanly under -D warnings
RUSTFLAGS="-D warnings" cargo clippy -p ruststack-server --all-targets --no-default-features
RUSTFLAGS="-D warnings" cargo clippy -p ruststack-server --all-targets --no-default-features --features s3
RUSTFLAGS="-D warnings" cargo clippy -p ruststack-server --all-targets --no-default-features --features core

# Run in-memory performance benchmark suite
cargo run --release -p ruststack-benchmarks -- --service s3 --iterations 10000 --format markdown

# Update dependencies (automatically respects 3-day min-publish-age cooldown)
cargo update
```

### Standalone Testcontainers Crates
`Testcontainers/rust-testcontainers` and `Testcontainers/rust-measure-alternatives` have their own `[workspace]` headers and `Cargo.lock` files. When updating dependencies or checking formatting/builds, update and check them independently from their directories.

---

## 6. CI / GitHub Actions Workflows

All Rust-building workflows are pinned to Rust **1.101.0**:
- `.github/workflows/ci.yml`: `cargo fmt --check`, `cargo clippy` (`RUSTFLAGS="-D warnings"`), `cargo test --workspace --all-targets --all-features`, plus Go and Rust Testcontainers suites against a locally built Docker image.
- `.github/workflows/release.yml`: Runs tests, cross-compiles 6 targets (`x86_64`/`aarch64` Linux `gnu`+`musl`, `aarch64`/`x86_64` macOS), builds and pushes multi-arch Docker image `ehlers320/ruststack`, and creates a GitHub Release on `v*` tags.
- `.github/workflows/benchmarks.yml`: Runs Criterion micro-benchmarks and `ruststack-benchmarks` across S3, SQS, SNS, EventBridge, SSM, SecretsManager, STS, and DynamoDB.
- `.github/workflows/compare-alternatives.yml`: Profiles startup time, RSS, and image size against MiniStack and LocalStack.
- `.github/workflows/pages.yml`: Deploys `./docs` to GitHub Pages.

---

## 7. Release Checklist

1. Ensure working tree is clean on `main` and all checks pass (`cargo fmt --all -- --check`, `RUSTFLAGS="-D warnings" cargo clippy --workspace --all-targets --all-features`, `cargo test --workspace --all-targets --all-features`).
2. Bump `[workspace.package].version` in `Cargo.toml`.
3. Refresh `Cargo.lock` (`cargo check --workspace` or `cargo update --workspace`).
4. Update the version references in `docs/index.html` (`softwareVersion` JSON-LD and `.brand-badge`).
5. Commit changes (`chore(release): bump version to vX.Y.Z`), create annotated/lightweight tag `vX.Y.Z`, and push `main` and the tag (`git push origin main && git push origin vX.Y.Z`). Pushing `v*` triggers `.github/workflows/release.yml` automatically.
