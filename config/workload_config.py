from __future__ import annotations

from pathlib import Path
from typing import Dict

import yaml


def load_workload_config() -> Dict[str, object]:
    config_path = Path(__file__).with_name("workload.yaml")
    if not config_path.exists():
        return {"db": "postgres"}
    content = config_path.read_text(encoding="utf-8")
    data = yaml.safe_load(content) or {}
    if not isinstance(data, dict):
        raise ValueError(f"Invalid workload config in {config_path}")
    if "db" not in data or data["db"] is None:
        data["db"] = "postgres"
    return data
