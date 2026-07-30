# Artifact Evaluation

## 1 Build

From the repository root:

```bash
docker build -t iso-checker:postgres18 .
```


## 2. Run

Mount `logs/` and `results/` when the output should survive removal of the container.

To run in background, replace `--rm` with `-d` in the `docker run` command.

All the estimated times are based on 64 core CPU and 512GB memory, using 32 verifier threads. 
The actual time may vary depending on the machine.

### 1. Ablation Study on random range-predicate workloads

Est time: ~24h
```bash
docker run --rm \
  -v "$PWD/logs:/workspace/iso-checker/logs" \
  -v "$PWD/results:/workspace/iso-checker/results" \
  iso-checker:postgres18 ablation
```

### 2. Ablation Study on standard key-value workloads

Est time: ~10h
```bash
docker run --rm \
  -v "$PWD/logs:/workspace/iso-checker/logs" \
  -v "$PWD/results:/workspace/iso-checker/results" \
  iso-checker:postgres18 std_benchmarks
```

### 3. Comparasion with baseline on random range-predicate workloads
Est time: ~12h
```bash
docker run --rm \
  -v "$PWD/logs:/workspace/iso-checker/logs" \
  -v "$PWD/results:/workspace/iso-checker/results" \
  iso-checker:postgres18 baseline-cav25
```

### 4. Scalability Study on random range-predicate workloads
Est time: ~24h
```bash
docker run --rm \
  -v "$PWD/logs:/workspace/iso-checker/logs" \
  -v "$PWD/results:/workspace/iso-checker/results" \
  iso-checker:postgres18 scalability
```

### 5. Reproduce isolation bugs
Est time: ~1min
```bash
docker run --rm \
  -v "$PWD/logs:/workspace/iso-checker/logs" \
  -v "$PWD/results:/workspace/iso-checker/results" \
  iso-checker:postgres18 reproduce
```

### 3. Customize
The experiment parameters can be customized by modifying scripts in `scripts/`. Detailed arguments can be found in related python scripts under `experiment/`.

After modifying the scripts, please rebuild the docker image and re-run the experiments to apply the changes.