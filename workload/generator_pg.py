import os
import sys
from typing import Dict

import psycopg2
from psycopg2 import errorcodes, extensions
from psycopg2.extras import RealDictCursor

try:
    from config.pg_db_config import load_db_config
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
    sys.path.append(os.path.join(os.path.dirname(__file__), ".."))
    from config.pg_db_config import load_db_config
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
    db_name = "Postgres"
    db_error_type = psycopg2.Error

    def load_default_db_config(self) -> Dict:
        return load_db_config()

    def _connect(self):
        conn = psycopg2.connect(**self.db_config)
        conn.autocommit = True
        return conn

    def _create_dict_cursor(self, conn):
        return conn.cursor(cursor_factory=RealDictCursor)

    def _begin_transaction(self, conn, cursor) -> None:
        cursor.execute("BEGIN ISOLATION LEVEL SERIALIZABLE")

    def _commit_transaction(self, conn, cursor) -> None:
        cursor.execute("COMMIT")

    def _rollback_transaction(self, conn, cursor) -> None:
        if conn.get_transaction_status() in (
            extensions.TRANSACTION_STATUS_INTRANS,
            extensions.TRANSACTION_STATUS_INERROR,
        ):
            cursor.execute("ROLLBACK")

    def _cursor_has_rows(self, cursor) -> bool:
        return cursor.description is not None

    def _is_retryable_error(self, exc: psycopg2.Error) -> bool:
        retryable_codes = {
            errorcodes.SERIALIZATION_FAILURE,
            errorcodes.DEADLOCK_DETECTED,
            errorcodes.LOCK_NOT_AVAILABLE,
        }
        return exc.pgcode in retryable_codes

    def _format_db_error(self, exc: psycopg2.Error) -> str:
        return f"[PG Error Code: {exc.pgcode}] {str(exc)}"

    def _with_returning(self, stmt: str) -> str:
        return f"{stmt} RETURNING {self.returning_columns}"
