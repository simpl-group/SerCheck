from __future__ import annotations

import os
from pathlib import Path
from typing import Dict

import yaml


def load_db_config() -> Dict[str, object]:
    config_path = Path(__file__).with_name("pg_db.yaml")
    content = config_path.read_text(encoding="utf-8")
    data = yaml.safe_load(content) or {}
    if not isinstance(data, dict):
        raise ValueError(f"Invalid db config in {config_path}")
    if "port" in data and data["port"] is not None:
        try:
            data["port"] = int(data["port"])
        except ValueError as exc:
            raise ValueError(f"Invalid port in {config_path}") from exc
    env_host = os.environ.get("DB_HOST")
    env_port = os.environ.get("DB_PORT")
    return {
        "user": os.environ.get("DB_USER") or data.get("user", "postgres"),
        "password": os.environ.get("DB_PASSWORD") or data.get("password", "password"),
        "host": env_host if env_host else data.get("host", "localhost"),
        "database": os.environ.get("DB_NAME") or data.get("database", "tx_iso"),
        "port": int(env_port) if env_port else data.get("port", 5432),
    }
