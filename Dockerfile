# syntax=docker/dockerfile:1

FROM rust:1.93-bookworm AS rust-builder

WORKDIR /build

COPY verifier_rs/Cargo.toml verifier_rs/Cargo.lock verifier_rs/
COPY history_converter/Cargo.toml history_converter/Cargo.lock history_converter/
COPY verifier_rs/src verifier_rs/src
COPY history_converter/src history_converter/src
RUN cargo build --locked --release --manifest-path verifier_rs/Cargo.toml
RUN cargo build --locked --release --manifest-path history_converter/Cargo.toml


FROM maven:3.9-eclipse-temurin-17 AS cobra-builder

WORKDIR /build/CobraBench

COPY CobraBench/pom.xml .
COPY CobraBench/src src
RUN --mount=type=cache,target=/root/.m2 \
    mvn --batch-mode --no-transfer-progress install -DskipTests


FROM postgres:18-bookworm

RUN apt-get update \
    && apt-get install --yes --no-install-recommends \
        openjdk-17-jre-headless \
        python3 \
        python3-pip \
        python3-venv \
        tini \
        util-linux \
    && rm -rf /var/lib/apt/lists/*

ENV VIRTUAL_ENV=/opt/iso-checker-venv
RUN python3 -m venv "${VIRTUAL_ENV}"
ENV PATH="${VIRTUAL_ENV}/bin:${PATH}"

COPY docker/requirements.txt /tmp/iso-checker-requirements.txt
RUN pip install --no-cache-dir --requirement /tmp/iso-checker-requirements.txt \
    && rm /tmp/iso-checker-requirements.txt

ENV DB_HOST=127.0.0.1 \
    ISO_CHECKER_SKIP_BUILD=1 \
    MPLCONFIGDIR=/tmp/matplotlib

WORKDIR /workspace/iso-checker

COPY config config
COPY experiment experiment
COPY workload workload
COPY reproduce reproduce
COPY scripts scripts
COPY verifier_rs/Cargo.toml verifier_rs/Cargo.lock verifier_rs/
COPY history_converter/Cargo.toml history_converter/Cargo.lock history_converter/
COPY --from=rust-builder /build/verifier_rs/target/release/verifier_rs \
    verifier_rs/target/release/verifier_rs
COPY --from=rust-builder /build/history_converter/target/release/history_converter \
    history_converter/target/release/history_converter

# These Java artifacts are used by baseline-cav25 and std_benchmarks. The CAV25
# jar resolves its runtime dependencies relative to its own directory.
COPY baselines/CheckConsistencyCAV25/benchbase-postgres/benchbase.jar \
    baselines/CheckConsistencyCAV25/benchbase-postgres/benchbase.jar
COPY baselines/CheckConsistencyCAV25/benchbase-postgres/lib \
    baselines/CheckConsistencyCAV25/benchbase-postgres/lib
COPY CobraBench/config.yaml.default CobraBench/config.yaml.default
COPY --from=cobra-builder /build/CobraBench/target/txnTest-1-jar-with-dependencies.jar \
    CobraBench/target/txnTest-1-jar-with-dependencies.jar

COPY docker/entrypoint.sh /usr/local/bin/iso-checker-entrypoint
RUN chmod +x /usr/local/bin/iso-checker-entrypoint \
    && mkdir -p logs results

EXPOSE 5432

ENTRYPOINT ["tini", "--", "/usr/local/bin/iso-checker-entrypoint"]
CMD ["help"]
