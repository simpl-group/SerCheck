from __future__ import annotations

import os
from pathlib import Path
from typing import Dict

import yaml


def load_mysql_db_config() -> Dict[str, object]:
    config_path = Path(__file__).with_name("mysql_db.yaml")
    if config_path.exists():
        content = config_path.read_text(encoding="utf-8")
        data = yaml.safe_load(content) or {}
        if not isinstance(data, dict):
            raise ValueError(f"Invalid mysql db config in {config_path}")
    else:
        data = {}
    if "port" in data and data["port"] is not None:
        try:
            data["port"] = int(data["port"])
        except ValueError as exc:
            raise ValueError(f"Invalid port in {config_path}") from exc
    env_host = os.environ.get("MYSQL_HOST")
    env_user = os.environ.get("MYSQL_USER")
    env_password = os.environ.get("MYSQL_PASSWORD")
    env_database = os.environ.get("MYSQL_DATABASE")
    env_port = os.environ.get("MYSQL_PORT")
    if env_port:
        try:
            env_port = int(env_port)
        except ValueError as exc:
            raise ValueError("Invalid MYSQL_PORT") from exc
    return {
        "user": env_user if env_user else data.get("user", "root"),
        "password": env_password if env_password else data.get("password", "password"),
        "host": env_host if env_host else data.get("host", "localhost"),
        "database": env_database if env_database else data.get("database", "tx_iso"),
        "port": env_port if env_port else data.get("port", 3306),
    }
