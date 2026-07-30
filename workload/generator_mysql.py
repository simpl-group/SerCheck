import os
from typing import Dict

import mysql.connector
from mysql.connector import errorcode
from mysql.connector.constants import ClientFlag

try:
    from config.mysql_db_config import load_mysql_db_config
    from workload.generator_base import BaseWorkloadGenerator
    from workload.constants import (
        DEFAULT_DB_MAX_RETRIES,
        DEFAULT_DB_RETRY_BACKOFF,
        DEFAULT_DB_RETRY_BACKOFF_CAP,
        DEFAULT_LOG_DIR,
        DEFAULT_NUM_SESSION,
        DEFAULT_OPS_PER_TX,
        DEFAULT_OVERLAP_PERCENTAGE,
        DEFAULT_READ_PERCENTAGE,
        DEFAULT_TABLE_SUFFIX,
        DEFAULT_TXS_PER_SESSION,
        DEFAULT_USE_EXTRA,
    )
except ModuleNotFoundError:
    import sys

    sys.path.append(os.path.join(os.path.dirname(__file__), ".."))
    from config.mysql_db_config import load_mysql_db_config
    from workload.generator_base import BaseWorkloadGenerator
    from workload.constants import (
        DEFAULT_DB_MAX_RETRIES,
        DEFAULT_DB_RETRY_BACKOFF,
        DEFAULT_DB_RETRY_BACKOFF_CAP,
        DEFAULT_LOG_DIR,
        DEFAULT_NUM_SESSION,
        DEFAULT_OPS_PER_TX,
        DEFAULT_OVERLAP_PERCENTAGE,
        DEFAULT_READ_PERCENTAGE,
        DEFAULT_TABLE_SUFFIX,
        DEFAULT_TXS_PER_SESSION,
        DEFAULT_USE_EXTRA,
    )

__all__ = [
    "DEFAULT_DB_MAX_RETRIES",
    "DEFAULT_DB_RETRY_BACKOFF",
    "DEFAULT_DB_RETRY_BACKOFF_CAP",
    "DEFAULT_LOG_DIR",
    "DEFAULT_NUM_SESSION",
    "DEFAULT_OPS_PER_TX",
    "DEFAULT_OVERLAP_PERCENTAGE",
    "DEFAULT_READ_PERCENTAGE",
    "DEFAULT_TABLE_SUFFIX",
    "DEFAULT_TXS_PER_SESSION",
    "DEFAULT_USE_EXTRA",
    "WorkloadGenerator",
]


class WorkloadGenerator(BaseWorkloadGenerator):
    db_name = "MySQL"
    db_error_type = mysql.connector.Error

    def load_default_db_config(self) -> Dict:
        return load_mysql_db_config()

    def _connect(self):
        config = dict(self.db_config)
        client_flags = list(config.get("client_flags", []))
        if ClientFlag.FOUND_ROWS not in client_flags:
            client_flags.append(ClientFlag.FOUND_ROWS)
        config["client_flags"] = client_flags
        return mysql.connector.connect(**config)

    def _create_dict_cursor(self, conn):
        return conn.cursor(dictionary=True)

    def _begin_transaction(self, conn, cursor) -> None:
        conn.start_transaction(isolation_level="SERIALIZABLE")

    def _cursor_has_rows(self, cursor) -> bool:
        return cursor.with_rows

    def _is_retryable_error(self, exc: mysql.connector.Error) -> bool:
        retryable_codes = {
            errorcode.ER_LOCK_DEADLOCK,
            errorcode.ER_LOCK_WAIT_TIMEOUT,
        }
        lock_nowait = getattr(errorcode, "ER_LOCK_NOWAIT", None)
        if lock_nowait is not None:
            retryable_codes.add(lock_nowait)
        return exc.errno in retryable_codes

    def _format_db_error(self, exc: mysql.connector.Error) -> str:
        return f"[MySQL Error Code: {exc.errno}] {str(exc)}"

    def _with_returning(self, stmt: str) -> str:
        raise NotImplementedError(
            "MySQL workload generator does not support RETURNING-based extra instrumentation"
        )
