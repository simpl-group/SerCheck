from pathlib import Path
import subprocess
import json

base = Path("logs/std_benchmarks/5threads_100txns_10keys_postgres")
logs = sorted(base.glob("raw/*/run_*/cobra/log"))

veristrong_bin = "VeriStrong/precompiled/builddir-release-veristrong/checker"
polysi_jar = "VeriStrong/tools/PolySI/build/libs/PolySI-1.0.0-SNAPSHOT.jar"

if not logs:
    print(f"No logs found under: {base.resolve()} (cwd={Path.cwd()})")
else:
    print(f"Found {len(logs)} logs")
for log_path in logs:
    print(f"\n=== {log_path} ===")

    vs_cmd = [
        veristrong_bin,
        str(log_path),
        "--history-type",
        "cobra-uv",
    ]
    ps_cmd = ["java", "-jar", polysi_jar, "audit", "--type=cobra", str(log_path)]

    vs = subprocess.run(vs_cmd, capture_output=True, text=True)
    ps = subprocess.run(ps_cmd, capture_output=True, text=True)

    print("VeriStrong rc:", vs.returncode)
    print(vs.stdout)
    print(vs.stderr)

    print("PolySI rc:", ps.returncode)
    print(ps.stdout)
    print(ps.stderr)
