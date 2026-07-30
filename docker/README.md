# PostgreSQL 18 experiment image

The image runs PostgreSQL 18 and the selected experiment in one container. It
contains Python, Java 17, the CAV25 and CobraBench artifacts, and release builds
of `verifier_rs` and `history_converter`.

## Build

From the repository root:

```bash
docker build -t iso-checker:postgres18 .
```

The build context must contain the CAV25 artifacts and CobraBench sources:

```text
baselines/CheckConsistencyCAV25/benchbase-postgres/benchbase.jar
baselines/CheckConsistencyCAV25/benchbase-postgres/lib/
CobraBench/
```

## Run

Mount `logs/` and `results/` when the output should survive removal of the
container:

```bash
docker run --rm \
  -v "$PWD/logs:/workspace/iso-checker/logs" \
  -v "$PWD/results:/workspace/iso-checker/results" \
  iso-checker:postgres18 ablation
```

Replace `ablation` with any of:

```text
baseline-cav25
reproduce
scalability
std_benchmarks
all
```

`all` runs the five experiments sequentially. PostgreSQL is initialized before
the first experiment and shut down cleanly after the last one.

The database defaults match `config/pg_db.yaml`:

```text
POSTGRES_USER=postgres
POSTGRES_PASSWORD=password
POSTGRES_DB=tx_iso
POSTGRES_MAX_CONNECTIONS=500
```

These variables can be overridden with `docker run -e`. The application-side
database configuration is derived from the same values automatically.
